# Several Rust libraries in one OCaml program

Several OCaml libraries may each ship Rust code built with ocaml-interop, and
one OCaml application may link them all. This document describes how that
works and what has been verified. Everything it describes is in this
repository: the shared core that such libraries depend on, a script that
hides each library's Rust symbols, and a test that links two libraries.

## The problem

Each library compiles its Rust into its own `staticlib` when the library is
built, never when the application is linked. A Rust `staticlib` contains
everything it uses, so each library's archive has its own copy of Rust std
and of ocaml-interop, with the same symbol names as every other copy.

Linking two such archives into one executable succeeds without an error or a
warning on Linux (GNU ld), macOS (ld64) and Windows (MinGW GNU ld). The
linker resolves each duplicated symbol to one copy, so the libraries silently
share state that each expects to own. For example, the second library's
`std::panic::set_hook` replaces the first library's hook. Code that works
with one library breaks once a second one is linked.

## Design

- **A shared core, linked once per executable by dune**: the opam package
  `ocaml-interop-c`, the dune library in `c/lib` (see
  [`c/README.md`](../c/README.md)). Its OCaml part defines the one
  `Ocaml_interop_c.Rust_panic` exception, the core's side of the version
  check, and `Ocaml_interop_c.teardown`. Its C part has Boxroot, the
  per-thread count of OCaml thread registrations with a global setup mutex,
  the Boxroot teardown, and accessors for the runtime's state. A library uses
  it when its Rust is built with `default-features = false` and the
  `without-ocamlopt` feature, which makes the Rust archive independent of the
  OCaml version, so it is built once per platform.
- **Each library's Rust archive is post-processed** so that every symbol it
  defines is local except the library's own entry points: the functions its
  OCaml code binds with `external`. The archive stays static, and its copies
  of std and ocaml-interop become private to it. Entry point names must be
  unique across libraries.
- **A two-way version check** between each Rust copy of ocaml-interop and the
  core, so that a library built against an incompatible core stops the
  program at startup instead of misbehaving.

## What the copies share through the core

Everything that must exist once per program, whichever libraries use it,
lives in the core rather than in each copy of ocaml-interop:

- **The version check.** Each library's OCaml module calls its Rust's check
  when it is initialised; each side rejects the other if their ABI versions
  are incompatible, and until a library's check has passed its exported
  functions panic. See [The version check](../c/README.md#the-version-check)
  and section 7.3 of the user guides.
- **One `Rust_panic` exception.** A panic in any library's exported function
  raises `Ocaml_interop_c.Rust_panic`, which the core registers. Each program
  used to register its own exception, and with several libraries the last
  registration won. See
  [The panic exception](../c/README.md#the-panic-exception).
- **The thread registration count.** OCaml does not count registrations:
  `caml_c_thread_register` returns 0 when the thread is already registered,
  when systhreads is not initialised, and on error alike, and
  `caml_c_thread_unregister` detaches a thread whoever registered it. When
  each copy registered threads itself, the first copy to release a thread at
  exit detached it while the others still used it. Every copy now acquires
  and releases threads through one count per thread in the core, so a thread
  stays registered until the last copy releases it, whatever order the
  copies' thread-local destructors run in. See
  [Thread registration](../c/README.md#thread-registration).
- **Boxroot and its teardown.** The program has one Boxroot, in which every
  copy roots values. OCaml programs that want its memory freed before they
  exit call `Ocaml_interop_c.teardown`; the copies no longer export
  `ocaml_interop_setup` and `ocaml_interop_teardown`, which would have been
  hidden with the rest of each copy. See [Teardown](../c/README.md#teardown).

## Hiding a library's symbols

`scripts/hide-symbols.sh INPUT.a KEEP_LIST OUTPUT.a` turns a Rust staticlib
into an archive with one object file in which only the symbols named in
`KEEP_LIST` (one per line, as C writes them) are defined and global.
Undefined symbols, such as the OCaml runtime's and Boxroot's, stay global so
the final link resolves them against the single copy in the executable.

- **macOS**: `cc -r -nostdlib -Wl,-all_load INPUT.a
  -Wl,-exported_symbols_list,LIST`. The list makes every other symbol a
  private extern, and the relocatable link makes private externs local.
- **Linux**: `ld -r --whole-archive INPUT.a`, then
  `objcopy --keep-global-symbols=LIST`, then
  `objcopy --remove-section=.group`. The last step is needed: the Rust
  objects put `DW.ref.rust_eh_personality` in a COMDAT group, and the final
  linker keeps only one copy of each group across all its inputs. Left in
  place, both libraries end up sharing one copy of that group, and the second
  library crashes on its first panic.
- **Windows (MinGW, x86_64 COFF)**: the Linux recipe (`ld -r --whole-archive`,
  then `objcopy --keep-global-symbols`) with the MinGW binutils
  (`x86_64-w64-mingw32-ld`, `-objcopy` and so on, which a MinGW OCaml
  installs), plus five COFF steps:
  1. Rust std's raw-dylib import-library members, which hold `.idata$N`
     sections, are kept out of `ld -r` and copied into the output archive
     unchanged. The final link assembles each DLL's import table by sorting
     those sections by member name, an order `ld -r` scrambles. They define
     only import symbols, which hold no state.
  2. `_tls_used` is renamed around `ld -r`. GNU ld's PE postscript runs even
     for a relocatable link, and fails it with "unable to fill in
     DataDictionary[9]" while the symbol is undefined.
  3. The `.pdata` sections are renamed around `ld -r`, because the same
     postscript sorts the function table in place. In a relocatable link
     that corrupts it (849 of 1861 entries started at 0), and SEH unwinding
     crashed on the first panic.
  4. Sections that were marked `IMAGE_SCN_LNK_REMOVE`, such as `.llvmbc`,
     are removed, because `ld -r` drops that flag and the final link would
     then place them in the program.
  5. The COMDAT flag is cleared from every section left with one, and the
     script fails if any COMDAT remains: the COFF counterpart of removing
     `.group` on Linux. With Rust 1.94.1, `.rdata$.refptr._tls_used` stayed
     COMDAT, and without this step every test crashed at startup.

  The script also leaves std's empty split-DWARF (`.dwo`) members out of a
  working copy of the archive, since objcopy refuses to rewrite an archive
  that holds them.

The script checks its output and fails, writing nothing, if:

- a defined global symbol is not in the list, or a listed symbol is not
  defined;
- on Linux, any section group is left;
- on Windows, any COMDAT section is left, hiding changed which symbols are
  undefined, `_tls_used` or a `.pdata` section was left renamed, or an import
  member defines anything but import symbols.

## What has been verified

On macOS arm64 (ld64), Linux aarch64 (GNU ld 2.40) and Windows x86_64 MinGW
(GNU ld 2.47, OCaml 5.5.1), with two Rust staticlibs built from the same
source and hidden as above:

- each library's panic hook sees only that library's panics;
- `catch_unwind` works in each library, including in threads it spawns;
- calls nested across libraries work when the inner library panics, whether
  the panic is caught inside it or raised to OCaml;
- thread-local destructors run separately for each copy.

`testing/two-libraries` checks this from OCaml: two OCaml libraries, each
with its own Rust crate built with `without-ocamlopt` and hidden by the
script, linked with the core into one executable. Its five original checks
are that each library's hook sees only its own panics, that a panic in either
library raises `Ocaml_interop_c.Rust_panic`, that nested calls between the
libraries through OCaml panic and unwind correctly, that both libraries share
the one Boxroot across collections and compactions, and that threads spawned
by either library call OCaml. It also checks that a thread entering OCaml
through both libraries stays registered until both have released it,
whichever library's thread-local destructors run first, and that domains and
threads register through both libraries at once without deadlocking. A
second program, `teardown.ml`, tears the shared Boxroot down through the
core while both libraries hold roots. The `Two libraries` workflow runs them
on Linux x86_64 for each supported OCaml version, on macOS arm64, and on
Windows x86_64 (MinGW). Without the hiding step, the link still succeeds on
all three platforms, and four of the five original checks fail; on Linux,
keeping the section groups crashes it.

## Still open

- Entry point names must be unique across every library in a program.
  Nothing checks this before the final link, which then fails.
- Only libraries whose Rust is built with `without-ocamlopt` can share a
  program. A default build compiles its own copy of the C, Boxroot included,
  into its archive, so a program can link at most one such library, and not
  together with `ocaml-interop-c`.
- The end-to-end version check test (`testing/two-libraries/version-mismatch`)
  does not run on Windows yet.
