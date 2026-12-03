#!/bin/sh
# Usage: scripts/hide-symbols.sh INPUT.a KEEP_LIST OUTPUT.a
#
# Turns a Rust static library into a static archive holding one object file in
# which every defined symbol is local except those named in KEEP_LIST.
#
# Every Rust staticlib carries its own copy of Rust std and of ocaml-interop.
# When one executable links several of them, the linker silently resolves the
# copies' identical symbols to one of them, so the libraries end up sharing
# std state they each expect to own (the panic hook, for one). Hiding
# everything but each library's entry points keeps the copies apart. See
# docs/multiple-rust-libraries.md.
#
# KEEP_LIST names one C symbol per line, as C writes it (no leading
# underscore on macOS); blank lines and lines starting with `#` are ignored.
# Undefined symbols (the OCaml runtime, Boxroot, libc) stay global, so the
# final link still resolves them.
#
# The output is checked before it is written, and the script fails if:
# - a defined global symbol is not in KEEP_LIST, or a listed symbol is not
#   defined;
# - on Linux, a COMDAT section group is left. The final linker keeps only
#   one copy of each group across all its inputs, so a group surviving in two
#   libraries (`DW.ref.rust_eh_personality` would) ends up shared by both,
#   and the second library crashes on its first panic.
#
# Platforms:
# - macOS: a relocatable link with ld64's -exported_symbols_list, which turns
#   unlisted symbols into private externs, which a relocatable link then makes
#   local. Needs the Xcode command line tools.
# - Linux: a relocatable link with GNU ld, then binutils objcopy to make
#   unlisted symbols local and drop the section groups.
# - Windows (COFF): not supported yet; the script fails.
#
# The tools can be overridden with CC (macOS), LD, OBJCOPY and READELF
# (Linux), NM and AR. On macOS, NM must be llvm-nm (Xcode's nm is). Each
# tool's output is written to a file before it is read, so that a tool that
# fails stops the script instead of passing an empty listing on.
set -eu

usage() {
  echo "usage: $0 INPUT.a KEEP_LIST OUTPUT.a" >&2
  exit 2
}

# Prints an error and stops.
fail() {
  echo "hide-symbols.sh: $*" >&2
  exit 1
}

[ "$#" -eq 3 ] || usage
input="$1"
keep_list="$2"
output="$3"

[ -f "$input" ] || fail "no such archive: $input"
[ -f "$keep_list" ] || fail "no such symbol list: $keep_list"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
object="$work/hidden.o"

# The symbols to keep, without comments or blank lines, sorted for `comm`.
sed -e 's/#.*//' -e 's/[[:space:]]//g' "$keep_list" | grep -v '^$' \
  | LC_ALL=C sort -u > "$work/keep"
[ -s "$work/keep" ] || fail "$keep_list lists no symbols"

case "$(uname -s)" in
  Darwin)
    # Mach-O symbol names carry a leading underscore.
    sed 's/^/_/' "$work/keep" > "$work/keep.macho"
    "${CC:-cc}" -r -nostdlib -o "$object" \
      -Wl,-all_load "$input" \
      -Wl,-exported_symbols_list,"$work/keep.macho"
    # -U: defined symbols only. --no-llvm-bc: read the Mach-O symbol table,
    # not the LLVM bitcode that Rust's std objects can embed, which an
    # Xcode nm older than the Rust compiler's LLVM fails to parse.
    "${NM:-nm}" --no-llvm-bc -g -U "$object" > "$work/nm"
    awk 'NF >= 3 { print $3 }' "$work/nm" | sed 's/^_//' \
      | LC_ALL=C sort -u > "$work/defined"
    ;;
  Linux)
    "${LD:-ld}" -r -o "$object" --whole-archive "$input"
    "${OBJCOPY:-objcopy}" --keep-global-symbols="$work/keep" "$object"
    "${OBJCOPY:-objcopy}" --remove-section=.group "$object"
    "${READELF:-readelf}" -S -W "$object" > "$work/sections"
    if grep -Eq '[[:space:]]GROUP[[:space:]]' "$work/sections"; then
      fail "COMDAT section groups remain in the output"
    fi
    "${NM:-nm}" -g --defined-only "$object" > "$work/nm"
    awk 'NF >= 3 { print $3 }' "$work/nm" | LC_ALL=C sort -u > "$work/defined"
    ;;
  MINGW* | MSYS* | CYGWIN* | Windows_NT)
    fail "Windows (COFF) is not supported yet; see docs/multiple-rust-libraries.md"
    ;;
  *)
    fail "unsupported platform: $(uname -s)"
    ;;
esac

# Every defined global must be listed, and every listed symbol defined.
LC_ALL=C comm -23 "$work/defined" "$work/keep" > "$work/unexpected"
LC_ALL=C comm -13 "$work/defined" "$work/keep" > "$work/missing"
if [ -s "$work/unexpected" ]; then
  echo "hide-symbols.sh: global symbols left that $keep_list does not list:" >&2
  sed 's/^/  /' "$work/unexpected" >&2
fi
if [ -s "$work/missing" ]; then
  echo "hide-symbols.sh: symbols in $keep_list that $input does not define:" >&2
  sed 's/^/  /' "$work/missing" >&2
fi
if [ -s "$work/unexpected" ] || [ -s "$work/missing" ]; then
  exit 1
fi

# Written beside the output and renamed, so a failure never leaves a partial
# archive where a build expects a finished one.
rm -f "$output.tmp"
"${AR:-ar}" rcs "$output.tmp" "$object"
mv "$output.tmp" "$output"
