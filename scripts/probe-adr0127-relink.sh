#!/usr/bin/env bash
# Rust invokes this linker once. Both links consume the very same objects.
set -euo pipefail

out=${SOFEL_ADR0127_RELINK_OUT:?}
mkdir -p "$out"
argv=("$@")
args=()
for ((i=0; i<${#argv[@]}; i++)); do
    if [[ "${argv[i]}" == -o ]]; then
        ((i+=1))
        cargo_out=${argv[i]}
    else
        args+=("${argv[i]}")
    fi
done
: "${cargo_out:?missing rustc linker output}"
printf '%s\n' "${args[@]}" > "$out/link-inputs.txt"

hash_inputs() {
    local entry
    for entry in "${args[@]}"; do
        case "$entry" in
            *.o|*.rlib|*.a)
                if [[ -f "$entry" ]]; then sha256sum "$entry"; fi ;;
        esac
    done
}
hash_inputs > "$out/objects-before.sha256"
test -s "$out/objects-before.sha256"

for active in ordinary prepared; do
    if [[ "$active" == ordinary ]]; then inactive=prepared; tag=A
    else inactive=ordinary; tag=B
    fi
    cat > "$out/$tag.ld" <<SECTIONS
SECTIONS {
  .sofel_probe_active 0x1200000 : {
    KEEP(*(.text.*apply_chain_context_${active}))
    FILL(0xcc)
    . = ADDR(.sofel_probe_active) + 0x1000;
  }
  .sofel_probe_inactive 0x1201000 : {
    KEEP(*(.text.*apply_chain_context_${inactive}))
    FILL(0xcc)
    . = ADDR(.sofel_probe_inactive) + 0x1000;
  }
  .sofel_probe_scanner 0x1202000 : { KEEP(*(.text.*20chain_rule_set_apply)) }
  .sofel_probe_collect 0x1203000 : { KEEP(*(.text.*20chain_rule_set_apply0EE9from_iter*)) }
  .sofel_probe_lookup 0x1204000 : { KEEP(*(.text.*29apply_prepared_chain_rule_set)) }
  .sofel_probe_entry 0x1205000 : { KEEP(*(.text.*19apply_chain_context)) }
  ASSERT(SIZEOF(.sofel_probe_scanner) > 0, "missing scanner")
  ASSERT(SIZEOF(.sofel_probe_collect) > 0, "missing collector")
  ASSERT(SIZEOF(.sofel_probe_lookup) > 0, "missing prepared lookup")
  ASSERT(SIZEOF(.sofel_probe_entry) > 0, "missing caller entry")
}
INSERT AFTER .text;
SECTIONS
    cc "${args[@]}" "-Wl,-T,$out/$tag.ld,-Map,$out/$tag-link.map" -o "$out/$tag"
done

hash_inputs > "$out/objects-after.sha256"
cmp "$out/objects-before.sha256" "$out/objects-after.sha256"

# The compiler emits a GOT-indirect jump in the freestanding entry.
# Assemble an equally sized direct jump to the fixed active slot, and
# use exactly those entry bytes in both executables.
cat > "$out/entry.S" <<'ASM'
.text
.byte 0xe9
.long 0x1200000 - 0x1205000 - 5
nop
ASM
cc -c "$out/entry.S" -o "$out/entry.o"
objcopy -O binary -j .text "$out/entry.o" "$out/entry.bin"
for tag in A B; do
    objdump -d --no-show-raw-insn -j .sofel_probe_entry "$out/$tag" > "$out/$tag-initial-entry.txt"
    awk '/^[[:space:]]+[[:xdigit:]]+:/ {
        ++count
        if ($2 != "jmp") exit 1
    } END { if (count != 1) exit 1 }' "$out/$tag-initial-entry.txt"
    objcopy --dump-section ".sofel_probe_entry=$out/$tag-original-entry.bin" "$out/$tag" "$out/entry-scratch"
    (( $(wc -c < "$out/$tag-original-entry.bin") == $(wc -c < "$out/entry.bin") ))
    objcopy --update-section ".sofel_probe_entry=$out/entry.bin" "$out/$tag" "$out/$tag-updated"
    mv "$out/$tag-updated" "$out/$tag"
done
rm "$out/entry-scratch"

for tag in A B; do
    readelf -WlS "$out/$tag" > "$out/$tag-elf.txt"
    nm -n -S --defined-only "$out/$tag" > "$out/$tag-symbols.txt"
    objdump -d --no-show-raw-insn \
      -j .sofel_probe_active -j .sofel_probe_entry -j .sofel_probe_scanner \
      -j .sofel_probe_collect -j .sofel_probe_lookup "$out/$tag" > "$out/$tag-disassembly.txt"
    objdump -d --no-show-raw-insn -j .sofel_probe_entry "$out/$tag" > "$out/$tag-entry.txt"
    grep -Eq 'jmp[[:space:]]+1200000' "$out/$tag-entry.txt"
    awk '$3 ~ /^[tT]$/ && $4 !~ /apply_chain_context_(ordinary|prepared)$/ { print $4, $1 }' \
        "$out/$tag-symbols.txt" | LC_ALL=C sort > "$out/$tag-background-text-symbols.txt"
    awk '/^  \[[[:space:]]*[0-9]+\]/ {
        sub(/^  \[[[:space:]]*[0-9]+\][[:space:]]*/, "")
        split($0, col, /[[:space:]]+/)
        if (col[7] ~ /X/) print col[1],col[3],col[5]
    }' "$out/$tag-elf.txt" > "$out/$tag-executable-sections.txt"
done
cmp "$out/A-background-text-symbols.txt" "$out/B-background-text-symbols.txt"
cmp "$out/A-executable-sections.txt" "$out/B-executable-sections.txt"

# Verify both swaps using real linker symbols, not just output section sizes.
printf 'variant\tsymbol\tlink_va\tsize\tmod64\tmod4096\n' > "$out/placement.tsv"
for tag in A B; do
    if [[ "$tag" == A ]]; then active=ordinary; inactive=prepared
    else active=prepared; inactive=ordinary; fi
    for field in active inactive scanner collect lookup entry; do
        case "$field" in
            active) pattern="apply_chain_context_${active}\$"; expected=0x1200000 ;;
            inactive) pattern="apply_chain_context_${inactive}\$"; expected=0x1201000 ;;
            scanner) pattern='20chain_rule_set_apply$'; expected=0x1202000 ;;
            collect) pattern='20chain_rule_set_apply0EE9from_iter'; expected=0x1203000 ;;
            lookup) pattern='29apply_prepared_chain_rule_set$'; expected=0x1204000 ;;
            entry) pattern='19apply_chain_context$'; expected=0x1205000 ;;
        esac
        row=$(awk -v pattern="$pattern" '$4 ~ pattern { print $1, $2; ++n } END { if (n != 1) exit 1 }' "$out/$tag-symbols.txt")
        read -r va size <<< "$row"
        (( 16#$va == expected ))
        printf '%s\t%s\t%s\t%s\t%d\t%d\n' "$tag" "$field" "$va" "$size" "$((16#$va%64))" "$((16#$va%4096))"
    done
done >> "$out/placement.tsv"

printf 'section\tsha256\n' > "$out/shared-executable-sha256.tsv"
while read -r section _va _size; do
    case "$section" in .sofel_probe_active|.sofel_probe_inactive) continue ;; esac
    for tag in A B; do
        objcopy --dump-section "$section=$out/$tag-section.bin" "$out/$tag" "$out/compare-scratch"
    done
    cmp "$out/A-section.bin" "$out/B-section.bin"
    digest=$(sha256sum "$out/A-section.bin" | awk '{print $1}')
    printf '%s\t%s\n' "$section" "$digest" >> "$out/shared-executable-sha256.tsv"
done < "$out/A-executable-sections.txt"
rm "$out"/{A-section.bin,B-section.bin,compare-scratch}
sha256sum "$out/A" "$out/B" > "$out/binaries.sha256"
cp "$out/A" "$cargo_out"
