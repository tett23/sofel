#!/bin/sh
# Build an archive and verify the extracted files and C ABI.
set -eu

if [ "$#" -ne 3 ]; then
    echo "usage: $0 TARGET OUTPUT-DIRECTORY RELEASE-TAG" >&2
    exit 2
fi
target=$1
out=$2
tag=$3
case $target in
    x86_64-unknown-linux-gnu) dynamic=libsofel_capi.so ;;
    aarch64-apple-darwin) dynamic=libsofel_capi.dylib ;;
    wasm32-wasip1) dynamic= ;;
    *) echo "unknown release target: $target" >&2; exit 2 ;;
esac

version=$(sh scripts/release-version.sh "$tag")
base=sofel-v$version-$target
# The notices of the standard library in the binaries (ADR 0262)
rust_licenses=$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html
if [ ! -s "$rust_licenses" ]; then
    echo "the toolchain has no $rust_licenses" >&2
    exit 1
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tree=$work/stage/$base
mkdir -p "$tree/include" "$tree/lib" "$work/extracted"
cp crates/sofel-capi/include/sofel.h "$tree/include/"
cp LICENSE THIRD_PARTY_NOTICES.md "$tree/"
mkdir -p "$tree/THIRD_PARTY_LICENSES/rust"
cp "$rust_licenses" "$tree/THIRD_PARTY_LICENSES/rust/"

metadata=$(cargo metadata --locked --format-version 1 --no-deps)
build_dir=$(printf '%s\n' "$metadata" | jq -er .target_directory)/$target/dist
if [ -n "$dynamic" ]; then
    cargo build --locked --profile dist --target "$target" -p sofel-cli --bins
    # rustc prints this target's system libraries for clients of the static library.
    if ! cargo rustc --locked --profile dist --color never --target "$target" \
        -p sofel-capi --lib -- --print native-static-libs 2>"$work/rustc.log"; then
        cat "$work/rustc.log" >&2
        exit 1
    fi
    native_libs=$(sed -n 's/.*native-static-libs: //p' "$work/rustc.log" | tail -n 1)
    test -n "$native_libs"
    mkdir -p "$tree/bin"
    binaries=$(printf '%s\n' "$metadata" | jq -er '
        .packages[] | select(.name == "sofel-cli")
        | .targets[] | select(.kind == ["bin"]) | .name
    ')
    for name in $binaries; do
        cp "$build_dir/$name" "$tree/bin/"
    done
    cp "$build_dir/$dynamic" "$tree/lib/"
    if [ "$target" = aarch64-apple-darwin ]; then
        # The compiler sets the build path as the install name.
        install_name_tool -id "@rpath/$dynamic" "$tree/lib/$dynamic"
        codesign --force --sign - "$tree/lib/$dynamic"
    fi
else
    cargo rustc --locked --profile dist --target "$target" -p sofel-capi --lib --crate-type staticlib
fi
cp "$build_dir/libsofel_capi.a" "$tree/lib/"

archive=$work/$base.tar.gz
tar -czf "$archive" -C "$work/stage" "$base"
tar -xzf "$archive" -C "$work/extracted"
package=$work/extracted/$base
cmp LICENSE "$package/LICENSE"
cmp THIRD_PARTY_NOTICES.md "$package/THIRD_PARTY_NOTICES.md"
cmp "$rust_licenses" "$package/THIRD_PARTY_LICENSES/rust/COPYRIGHT-library.html"
cmp crates/sofel-capi/include/sofel.h "$package/include/sofel.h"
test -s "$package/lib/libsofel_capi.a"

numeric=${version%%-*}
major=${numeric%%.*}
minor_patch=${numeric#*.}
minor=${minor_patch%%.*}
patch=${minor_patch#*.}
cat > "$work/version.c" <<'C'
#include <sofel.h>

_Static_assert(SOFEL_VERSION_MAJOR == EXPECT_MAJOR && SOFEL_VERSION_MAJOR <= 255, "wrong major version");
_Static_assert(SOFEL_VERSION_MINOR == EXPECT_MINOR && SOFEL_VERSION_MINOR <= 255, "wrong minor version");
_Static_assert(SOFEL_VERSION_PATCH == EXPECT_PATCH && SOFEL_VERSION_PATCH <= 255, "wrong patch version");

int main(void) {
    return sofel_version() == SOFEL_VERSION ? 0 : 1;
}
C

set -- -std=c11 -Wall -Wextra -Werror -I"$package/include" \
    "-DEXPECT_MAJOR=$major" "-DEXPECT_MINOR=$minor" "-DEXPECT_PATCH=$patch" \
    "$work/version.c"
if [ -n "$dynamic" ]; then
    case $target in
        x86_64-unknown-linux-gnu)
            test "$(uname -sm)" = 'Linux x86_64'
            file "$package/lib/$dynamic" | grep -E 'ELF .*shared object, x86-64'
            ;;
        aarch64-apple-darwin)
            test "$(uname -sm)" = 'Darwin arm64'
            file "$package/lib/$dynamic" | grep -E 'Mach-O .*arm64'
            ;;
    esac
    for name in $binaries; do
        test -x "$package/bin/$name"
        "$package/bin/$name" --help > /dev/null
    done
    # The whitespace-separated flags are produced by the invoking rustc.
    # shellcheck disable=SC2086
    "${CC:-cc}" "$@" "$package/lib/libsofel_capi.a" -o "$work/version-static" $native_libs
    "$work/version-static"
    "${CC:-cc}" "$@" -L"$package/lib" -lsofel_capi "-Wl,-rpath,$package/lib" -o "$work/version-dynamic"
    "$work/version-dynamic"
else
    sdk=$(sh bench/fetch-wasi-sdk.sh)
    "$sdk/bin/clang" --target=wasm32-wasip1 "$@" "$package/lib/libsofel_capi.a" -o "$work/version.wasm"
    "${WASMTIME:-wasmtime}" run "$work/version.wasm"
fi

mkdir -p "$out"
mv "$archive" "$out/"
printf 'Verified %s\n' "$base.tar.gz"
