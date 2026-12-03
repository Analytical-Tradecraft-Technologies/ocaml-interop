#!/bin/sh
# Usage: scripts/hide-symbols.sh INPUT.a KEEP_LIST OUTPUT.a
#
# Turns a Rust static library into a static archive holding one object file in
# which every defined symbol is local except those named in KEEP_LIST. On
# Windows the archive also holds, unchanged, the import-library members that
# Rust std carries (see below).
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
#   crashes on its first panic; on Windows, `.refptr._tls_used` would (with
#   Rust 1.94), and the program crashes at startup;
# - on Windows, hiding changed which symbols are undefined, or `_tls_used`
#   or a `.pdata` section was left renamed.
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
#   PE link needs four more steps, explained below: std's import-library
#   members are kept out of it, `_tls_used` and the `.pdata` sections are
#   renamed around it, and the sections it no longer marks as left out of
#   programs are removed. The script fails if a kept import member defines
#   anything but import symbols.
#
# The tools can be overridden with CC (macOS), LD, OBJCOPY and READELF
# (Linux), OBJDUMP (Windows), NM and AR. On macOS, NM must be llvm-nm
# (Xcode's nm is). On Windows each defaults to its `x86_64-w64-mingw32-`
# name when that is on PATH, as with the Cygwin-hosted MinGW toolchain that
# opam installs, and to its plain name otherwise. Each tool's output is
# written to a file before it is read, so that a tool that fails stops the
# script instead of passing an empty listing on.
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

# Fails unless every global symbol that the given dlltool-style import
# members define is an import symbol: `__imp_NAME`, the stub `NAME` beside
# it, or the `_head_` and `_iname` symbols of an import library's head and
# tail. Windows only; uses $nm and $work.
check_import_members() {
  "$nm" -g --defined-only "$@" > "$work/imports.nm"
  awk '
    NF == 1 && /:$/ { member = $1; next }
    NF >= 3 { defined[member, $3] = 1; names[member, $3] = $3 }
    END {
      for (key in names) {
        split(key, part, SUBSEP)
        name = names[key]
        if (name !~ /^__imp_/ && name !~ /^_head_/ && name !~ /_iname$/ \
            && !((part[1], "__imp_" name) in defined)) {
          print part[1] ": " name
        }
      }
    }' "$work/imports.nm" > "$work/imports.unexpected"
  if [ -s "$work/imports.unexpected" ]; then
    echo "hide-symbols.sh: import members define non-import symbols:" >&2
    sed 's/^/  /' "$work/imports.unexpected" >&2
    exit 1
  fi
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
# The positional parameters now list the members that go into the output
# archive unchanged beside the hidden object; only Windows sets any.
set --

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

    # std also carries import libraries for the DLL functions it binds with
    # raw-dylib (ProcessPrng, WaitOnAddress, ...), as dlltool-style members
    # holding `.idata$N` sections: a head, a stub per function, and a tail.
    # The final link puts each DLL's import table together by sorting those
    # sections by member name, which a relocatable link would lose (the
    # program then starts with broken imports), so these members stay out of
    # it and go into the output archive unchanged. They define only import
    # symbols, which are the same in every library and hold no state, so the
    # final link takes them from whichever library it reads first.
    "$objdump" -h -w "$archive" > "$work/input.sections"
    awk '/file format/ { member = $1; sub(/:$/, "", member) }
      $2 ~ /^\.idata\$/ { print member }' "$work/input.sections" \
      | LC_ALL=C sort -u > "$work/imports"
    mkdir "$work/imports.d"
    if [ -s "$work/imports" ]; then
      # Extracting a name twice would keep only one of the members.
      LC_ALL=C sort "$work/members" | uniq -d > "$work/duplicates"
      if grep -Fxqf "$work/imports" "$work/duplicates"; then
        fail "$input has several import members with the same name"
      fi
      # shellcheck disable=SC2046 # member names hold no spaces
      (cd "$work/imports.d" && "$archiver" x "$archive" $(cat "$work/imports"))
      # shellcheck disable=SC2046
      "$archiver" d "$archive" $(cat "$work/imports")
      check_import_members "$work/imports.d"/*
      set -- "$work/imports.d"/*
    fi

    # GNU ld fills in a PE image's data directories and sorts its function
    # table at the end of every link (`_bfd_XXi_final_link_postscript`),
    # relocatable ones included, where neither makes sense, so two things
    # are hidden from it by renaming them for the relocatable link and back
    # after:
    # - `_tls_used`, the TLS directory that the MinGW runtime defines, which
    #   std references so that the final link gives the program one. Left
    #   undefined, it fails the link ("unable to fill in DataDictionary[9]").
    # - The `.pdata` sections, the function table that SEH unwinding looks
    #   functions up in. Sorting a relocatable link's entries, which are not
    #   addresses yet, left hundreds of them starting at offset 0, and the
    #   program crashed on its first panic.
    tls_alias=hide_symbols_sh_tls_used
    pdata_alias=.hspdata
    if awk -v alias="$pdata_alias" 'index($2, alias) == 1 { found = 1 }
        END { exit !found }' "$work/input.sections"; then
      fail "$input already has $pdata_alias sections"
    fi
    awk -v alias="$pdata_alias" '$2 ~ /^\.pdata/ {
      print "--rename-section=" $2 "=" alias substr($2, 7)
    }' "$work/input.sections" | LC_ALL=C sort -u > "$work/pdata.hide"
    "$objcopy" --redefine-sym "_tls_used=$tls_alias" "@$work/pdata.hide" \
      "$archive"
    "$ld" -r -o "$object" --whole-archive "$archive"
    "$objdump" -h -w "$object" > "$work/sections"
    awk -v alias="$pdata_alias" 'index($2, alias) == 1 {
      print "--rename-section=" $2 "=.pdata" substr($2, length(alias) + 1)
    }' "$work/sections" > "$work/pdata.restore"
    "$objcopy" --redefine-sym "$tls_alias=_tls_used" "@$work/pdata.restore" \
      "$object"

    # The relocatable link drops the flag that tells the linker to leave a
    # section out of the program (IMAGE_SCN_LNK_REMOVE, objdump's EXCLUDE),
    # so the final link would place those sections in the program; the LLVM
    # bitcode in `.llvmbc` fails it with "section below image base". Such
    # sections never belong in a program, so they are removed, except
    # `.drectve`: it holds linker directives, and PE links recognise it by
    # name.
    awk '/EXCLUDE/ && $2 != ".drectve" { print "--remove-section=" $2 }' \
      "$work/input.sections" | LC_ALL=C sort -u > "$work/excluded"
    if [ -s "$work/excluded" ]; then
      "$objcopy" "@$work/excluded" "$object"
    fi

    "$nm" -u "$object" > "$work/undefined.linked"
    "$objcopy" --keep-global-symbols="$work/keep" "$object"

    # The relocatable link can keep a few COMDAT sections, such as the
    # `.refptr.NAME` pointers through which code reaches data, keyed by the
    # symbol they point to. Both libraries' copies would have the same key,
    # so the final link would keep one and discard the other, which its
    # library still uses: with Rust 1.94, the program crashed at startup
    # reading `.refptr._tls_used`. So each COMDAT section gets its flags back
    # without the COMDAT one, from objdump's listing: `objdump -h -w` prints
    # the name in the second field and the flags from the eighth, up to the
    # COMDAT details.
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
    if grep -Fq "$pdata_alias" "$work/sections"; then
      fail "$pdata_alias sections were not renamed back to .pdata"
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
"$archiver" rcs "$output.tmp" "$object" "$@"
mv "$output.tmp" "$output"
