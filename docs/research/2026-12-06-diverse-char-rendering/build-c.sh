#!/bin/sh
# Build FreeType (with optional PNG for CBDT/sbix), HarfBuzz (core + hb-raster),
# and the research comparison shim into target/diverse-bench-c/<TARGET>/.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
target=${1:-$(rustc -vV | awk '/^host:/ { print $2 }')}
ft=$root/target/testdata/freetype
hb=$root/target/testdata/harfbuzz
out=$root/target/diverse-bench-c/$target
obj=$out/obj

for d in "$ft/include" "$hb/src"; do
  if [ ! -d "$d" ]; then
    echo "build-c.sh: $d is missing; run scripts/fetch-testdata.sh first" >&2
    exit 1
  fi
done

cc=${CC:-cc}
cxx=${CXX:-c++}
ar=${AR:-ar}
flags="-O2 -DNDEBUG -ffp-contract=off"

# Locate libpng if available so FreeType CBDT/sbix and HarfBuzz hb-raster PNG decode work.
png_cflags=""
png_libs=""
if command -v pkg-config >/dev/null 2>&1 && pkg-config --exists libpng 2>/dev/null; then
  png_cflags=$(pkg-config --cflags libpng)
  png_libs=$(pkg-config --libs libpng)
elif [ -d /opt/homebrew/opt/libpng/include ] && [ -d /opt/homebrew/opt/libpng/lib ]; then
  png_cflags="-I/opt/homebrew/opt/libpng/include"
  png_libs="-L/opt/homebrew/opt/libpng/lib -lpng -lz"
elif ls -d /nix/store/*-libpng*-dev/include >/dev/null 2>&1; then
  inc=$(ls -d /nix/store/*-libpng*-dev/include | tail -n 1)
  lib=$(ls -d /nix/store/*-libpng*-1.*/lib | grep -v -- '-dev' | tail -n 1 || true)
  if [ -n "$inc" ] && [ -n "$lib" ]; then
    png_cflags="-I$inc"
    png_libs="-L$lib -Wl,-rpath,$lib -lpng16 -lz"
  fi
fi

ft_png_flag=""
hb_png_flag=""
if [ -n "$png_cflags" ]; then
  ft_png_flag="-DFT_CONFIG_OPTION_USE_PNG"
  hb_png_flag="-DHAVE_PNG"
fi

rm -rf "$obj"
mkdir -p "$obj/ft" "$obj/hb" "$obj/shim" "$out"

for f in \
  base/ftsystem.c base/ftinit.c base/ftdebug.c base/ftbase.c \
  base/ftbbox.c base/ftglyph.c base/ftbitmap.c base/ftmm.c \
  base/fttype1.c base/ftgasp.c base/ftbdf.c base/ftcid.c base/ftpfr.c \
  base/ftwinfnt.c base/ftfstype.c base/ftotval.c \
  sfnt/sfnt.c truetype/truetype.c cff/cff.c cid/type1cid.c \
  type1/type1.c type42/type42.c pfr/pfr.c winfonts/winfnt.c \
  pcf/pcf.c bdf/bdf.c psaux/psaux.c psnames/psnames.c \
  pshinter/pshinter.c autofit/autofit.c smooth/smooth.c \
  raster/raster.c sdf/sdf.c gzip/ftgzip.c lzw/ftlzw.c otvalid/otvalid.c
do
  # shellcheck disable=SC2086
  $cc $flags -w -DFT2_BUILD_LIBRARY '-DFT_CONFIG_MODULES_H=<ftmodule.h>' $ft_png_flag $png_cflags \
    -I "$root/tools/ft-dump" -I "$ft/include" \
    -c "$ft/src/$f" -o "$obj/ft/$(echo "$f" | tr / _).o"
done

# HarfBuzz core (harfbuzz.cc) + hb-ft + hb-raster (draw, image, paint).
# shellcheck disable=SC2086
$cxx $flags -std=c++11 -fno-exceptions -fno-rtti -fno-threadsafe-statics -w \
  -DHAVE_FREETYPE -I "$ft/include" -I "$hb/src" -c "$hb/src/harfbuzz.cc" -o "$obj/hb/harfbuzz.o"
for rf in hb-raster-draw.cc hb-raster-image.cc hb-raster-paint.cc; do
  # shellcheck disable=SC2086
  $cxx $flags -std=c++11 -fno-exceptions -fno-rtti -fno-threadsafe-statics -w \
    -DHB_EXPERIMENTAL_API $hb_png_flag $png_cflags \
    -I "$hb/src" -c "$hb/src/$rf" -o "$obj/hb/${rf%.cc}.o"
done

# shellcheck disable=SC2086
$cc $flags -DHB_EXPERIMENTAL_API $ft_png_flag -I "$ft/include" -I "$hb/src" \
  -c "$here/c/ref_shim.c" -o "$obj/shim/ref_shim.o"

rm -f "$out/libfreetype.a" "$out/libharfbuzz.a" "$out/librefshim.a"
$ar rcs "$out/libfreetype.a" "$obj"/ft/*.o
$ar rcs "$out/libharfbuzz.a" "$obj"/hb/*.o
$ar rcs "$out/librefshim.a" "$obj"/shim/*.o

printf '%s\n' "$png_libs" > "$out/png_libs.txt"
echo "$out"
