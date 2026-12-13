#!/usr/bin/env ruby
# Diagnostic only. Copy a locally built ELF and force its private cache probe to return false.
source, target = ARGV
abort 'usage: stub-native-probe.rb INPUT_ELF NEW_OUTPUT_ELF' unless ARGV.length == 2
bytes = File.binread(source)
abort 'expected little-endian ELF64' unless bytes.start_with?("\x7fELF\x02\x01".b)
read16 = ->(at) { bytes.byteslice(at, 2).unpack1('v') }
read32 = ->(at) { bytes.byteslice(at, 4).unpack1('V') }
read64 = ->(at) { bytes.byteslice(at, 8).unpack1('Q<') }
instruction = case read16.call(18)
              when 62 then "\x31\xc0\xc3".b # xor eax,eax; ret
              when 183 then "\x00\x00\x80\x52\xc0\x03\x5f\xd6".b # mov w0,#0; ret
              else abort 'unsupported ELF machine'
              end
sections = read64.call(40)
stride = read16.call(58)
count = read16.call(60)
section = ->(index) do
  abort 'out-of-range ELF section index' unless index < count
  sections + stride * index
end
matches = []
count.times do |index|
  header = section.call(index)
  next unless read32.call(header + 4) == 2 # SHT_SYMTAB
  location = read64.call(header + 24)
  size = read64.call(header + 32)
  strings = read64.call(section.call(read32.call(header + 40)) + 24)
  stride_sym = read64.call(header + 56)
  abort 'unexpected ELF symbol size' unless stride_sym == 24
  (size / stride_sym).times do |i|
    sym = location + i * stride_sym
    next unless (bytes.getbyte(sym + 4) & 15) == 2 # STT_FUNC
    name_at = strings + read32.call(sym)
    name = bytes.byteslice(name_at...bytes.index("\0", name_at))
    next unless /\d+nominal_glyph_probe(?:\.llvm\.\d+)?\z/.match?(name)
    matches << [sym, name]
  end
end
abort "expected one private probe symbol, found #{matches.length}" unless matches.length == 1
sym, name = matches.first
header = section.call(read16.call(sym + 6))
abort 'probe section is not executable' unless (read64.call(header + 8) & 4) != 0
offset = read64.call(sym + 8) - read64.call(header + 16) + read64.call(header + 24)
size = read64.call(sym + 16)
# Retain a landing pad on targets that use branch target identification.
landing = bytes.byteslice(offset, 4)
if /\A(?:\xf3\x0f\x1e\xfa|\x5f\x24\x03\xd5)\z/n.match?(landing)
  offset += 4
  size -= 4
end
abort 'probe is shorter than the diagnostic return' unless size >= instruction.bytesize
previous = bytes.byteslice(offset, instruction.bytesize)
bytes[offset, instruction.bytesize] = instruction
File.open(target, File::WRONLY | File::CREAT | File::EXCL, File.stat(source).mode & 0o777) do |f|
  f.binmode
  f.write(bytes)
end
puts "patched #{name} at file offset 0x#{offset.to_s(16)}: #{previous.unpack1('H*')} -> #{instruction.unpack1('H*')}"
