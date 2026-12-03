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
# - on Linux, a COMDAT section group is left, or on Windows, a COMDAT
#   section. The final linker keeps only one copy of each COMDAT across all
#   its inputs, so one surviving in two libraries ends up shared by both:
#   on Linux, `DW.ref.rust_eh_personality` would, and the second library
#   crashes on its first panic; on Windows, the `.refptr` pointer to
#   ocaml-interop's thread-local runtime would;
# - on Windows, the relocatable link or the hiding changed which symbols are
#   undefined.
#
# Platforms:
# - macOS: a relocatable link with ld64's -exported_symbols_list, which turns
#   unlisted symbols into private externs, which a relocatable link then makes
#   local. Needs the Xcode command line tools.
# - Linux: a relocatable link with GNU ld, then binutils objcopy to make
#   unlisted symbols local and drop the section groups.
# - Windows (MinGW, x86_64 COFF): the same with MinGW binutils, which a
#   MinGW OCaml installs; COFF has no section groups, so objcopy clears the
#   COMDAT flag of each section left with one instead. GNU ld's relocatable
#   PE link needs two more steps, explained below: `_tls_used` is renamed
#   around it, and the sections it no longer marks as left out of programs
#   are removed.
#
# The tools can be overridden with CC (macOS), LD, OBJCOPY and READELF
# (Linux), OBJDUMP (Windows), NM and AR. On macOS, NM must be llvm-nm
# (Xcode's nm is). On Windows each defaults to its `x86_64-w64-mingw32-`
# name when that is on PATH, as under Cygwin, and to its plain name
# otherwise, as under MSYS2. Each tool's output is written to a file before
# it is read, so that a tool that fails stops the script instead of passing
# an empty listing on.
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
# The archiver that writes the output; Windows picks MinGW's below.
archiver="${AR:-ar}"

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
    prefix=
    if command -v x86_64-w64-mingw32-ld > /dev/null 2>&1; then
      prefix=x86_64-w64-mingw32-
    fi
    ld="${LD:-${prefix}ld}"
    objcopy="${OBJCOPY:-${prefix}objcopy}"
    objdump="${OBJDUMP:-${prefix}objdump}"
    nm="${NM:-${prefix}nm}"
    archiver="${AR:-${prefix}ar}"

    # Rust's windows-gnu std ships split-DWARF `.dwo` members, which hold no
    # sections. objcopy refuses to rewrite an archive containing them, and no
    # link reads them, so a working copy of the archive leaves them out.
    archive="$work/input.a"
    cp "$input" "$archive"
    "$archiver" t "$archive" > "$work/members"
    grep '\.dwo$' "$work/members" > "$work/dwo" || true
    if [ -s "$work/dwo" ]; then
      # shellcheck disable=SC2046 # member names hold no spaces
      "$archiver" d "$archive" $(cat "$work/dwo")
    fi

    # std references `_tls_used`, the TLS directory that the MinGW runtime
    # defines, so that the final link gives the program one and runs std's
    # thread-local destructors. GNU ld (2.40 to 2.44 at least) fails a
    # relocatable PE link that leaves `_tls_used` undefined ("unable to fill
    # in DataDictionary[9]"), so it is renamed for that link and back after.
    tls_alias=hide_symbols_sh_tls_used
    "$objcopy" --redefine-sym "_tls_used=$tls_alias" "$archive"
    "$ld" -r -o "$object" --whole-archive "$archive"
    "$objcopy" --redefine-sym "$tls_alias=_tls_used" "$object"

    # The relocatable link drops the flag that tells the linker to leave a
    # section out of the program (IMAGE_SCN_LNK_REMOVE, objdump's EXCLUDE),
    # so the final link would place those sections in the program; the LLVM
    # bitcode in `.llvmbc` fails it with "section below image base". Such
    # sections never belong in a program, so they are removed, except
    # `.drectve`: it holds linker directives, and PE links recognise it by
    # name.
    "$objdump" -h -w "$archive" > "$work/input.sections"
    awk '/EXCLUDE/ && $2 != ".drectve" { print "--remove-section=" $2 }' \
      "$work/input.sections" | LC_ALL=C sort -u > "$work/excluded"
    if [ -s "$work/excluded" ]; then
      "$objcopy" "@$work/excluded" "$object"
    fi

    "$nm" -u "$object" > "$work/undefined.linked"
    "$objcopy" --keep-global-symbols="$work/keep" "$object"

    # The relocatable link keeps a few COMDAT sections, such as the
    # `.refptr.NAME` pointers through which code reaches data, named after
    # the symbol they point to. Both libraries' copies would have the same
    # names, so each COMDAT section gets its flags back without the COMDAT
    # one, from objdump's listing: `objdump -h -w` prints the name in the
    # second field and the flags from the eighth, up to the COMDAT details.
    "$objdump" -h -w "$object" > "$work/sections"
    awk '/LINK_ONCE/ {
      flags = ""
      for (i = 8; i <= NF && $i !~ /^\(COMDAT/; i++) {
        flag = tolower($i)
        sub(/,$/, "", flag)
        if (flag != "reloc" && flag !~ /^link_once/) {
          flags = flags (flags == "" ? "" : ",") flag
        }
      }
      print "--set-section-flags=" $2 "=" flags
    }' "$work/sections" > "$work/decomdat"
    if [ -s "$work/decomdat" ]; then
      "$objcopy" "@$work/decomdat" "$object"
    fi

    "$objdump" -h -w "$object" > "$work/sections"
    if grep -q LINK_ONCE "$work/sections"; then
      fail "COMDAT sections remain in the output"
    fi
    "$nm" -u "$object" > "$work/undefined.hidden"
    if ! cmp -s "$work/undefined.linked" "$work/undefined.hidden"; then
      fail "hiding changed the output's undefined symbols"
    fi
    if grep -q "$tls_alias" "$work/undefined.hidden"; then
      fail "$tls_alias was not renamed back to _tls_used"
    fi
    "$nm" -g --defined-only "$object" > "$work/nm"
    awk 'NF >= 3 { print $3 }' "$work/nm" | LC_ALL=C sort -u > "$work/defined"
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
"$archiver" rcs "$output.tmp" "$object"
mv "$output.tmp" "$output"
