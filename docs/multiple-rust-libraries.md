# Several Rust libraries in one OCaml program

Several OCaml libraries may each ship Rust code built with ocaml-interop, and
one OCaml application may link them all. This document describes how that is
meant to work, what has been verified, and what is still to do. The first
part, a tool that hides a library's Rust symbols and a test that links two
such libraries, is in this repository; the rest is planned.

## The problem

Each library compiles its Rust into its own `staticlib` when the library is
built, never when the application is linked. A Rust `staticlib` contains
everything it uses, so each library's archive has its own copy of Rust std
and of ocaml-interop, with the same symbol names as every other copy.

Linking two such archives into one executable succeeds without an error or a
warning on Linux (GNU ld) and macOS (ld64). The linker resolves each
duplicated symbol to one copy, so the libraries silently share state that
each expects to own. For example, the second library's
`std::panic::set_hook` replaces the first library's hook. Code that works with
one library breaks once a second one is linked.

## Design

- **A shared core, linked once per executable by dune.** It has an OCaml part
  (one `RustPanic` exception, and a registry of versions for a handshake with
  each library's Rust) and a small C part: Boxroot, a per-thread count of
  OCaml thread registrations with a global mutex, and accessors for the
  runtime's state. The C part exists today as the dune library
  `ocaml_interop_c` in `c/lib` (see `c/README.md`). It is used when the Rust
  is built with `default-features = false` and the `without-ocamlopt`
  feature, which makes the Rust archive independent of the OCaml version, so
  it is built once per platform.
- **Each library's Rust archive is post-processed** so that every symbol it
  defines is local except the library's own entry points: the functions its
  OCaml code binds with `external`. The archive stays static, and its copies
  of std and ocaml-interop become private to it. Entry point names must be
  unique across libraries.
- **A two-way version check** between each Rust copy of ocaml-interop and the
  core, so a library built against an incompatible core fails at startup
  instead of misbehaving.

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
- **Windows (MinGW, COFF)**: not supported yet; the script fails with a
  message saying so.

The script checks its output and fails, writing nothing, if a defined global
symbol is not in the list, if a listed symbol is not defined, or, on Linux, if
any section group is left.

## What has been verified

On macOS arm64 (ld64) and Linux aarch64 (GNU ld 2.40), with two Rust
staticlibs built from the same source and hidden as above:

- each library's panic hook sees only that library's panics;
- `catch_unwind` works in each library, including in threads it spawns;
- calls nested across libraries work when the inner library panics, whether
  the panic is caught inside it or raised to OCaml;
- thread-local destructors run separately for each copy.

`testing/two-libraries` checks the OCaml side of this: two OCaml libraries,
each with its own Rust crate built with `without-ocamlopt` and hidden by the
script, linked with `ocaml_interop_c` into one executable. It checks that
each library's hook sees only its own panics, that a panic in either library
raises `RustPanic`, that nested calls between the libraries through OCaml
panic and unwind correctly, that both libraries share the one Boxroot across
collections and compactions, and that threads spawned by either library call
OCaml. The `Two libraries` workflow runs it on Linux x86_64 for each
supported OCaml version and on macOS arm64. It is disabled on Windows.
Without the hiding step, the link still succeeds and four of its five checks
fail; on Linux, keeping the section groups crashes it.

Two facts about OCaml 5.2 to 5.5 shape the planned thread registration
count:

- `caml_c_thread_register` returns 0 when the thread is already registered,
  when systhreads is not initialised, and on error alike, so a caller cannot
  tell whether it should unregister later.
- `caml_c_thread_unregister` detaches any registered thread; it does not
  count registrations.

Each copy of ocaml-interop registers a thread on its first call into OCaml
from that thread, and unregisters it from a thread-local destructor only if
its own registration returned 1. With two copies, only the copy that
registered the thread unregisters it, when its destructor runs; any
thread-local destructor in either copy that runs after that and calls OCaml
finds the thread detached. Rust runs thread-local destructors in reverse
order of first use on macOS and Linux, so whether this happens depends on the
order in which the thread first used each value.

## Follow-up changes

1. **Two-way version check.** Each Rust copy registers its ocaml-interop
   version with the core at startup and checks the core's version; the core
   rejects copies it is incompatible with. (The C declarations that the Rust
   uses are already generated with bindgen and checked against the core's
   headers in CI; see `c/README.md`.)
2. **One `RustPanic` exception** in the core's OCaml module. Today each
   program registers its own exception as `"rust_panic_exn"`; with several
   libraries, the last registration would win.
3. **A per-thread registration count and a global mutex in the core's C.**
   Every copy registers and unregisters threads through it, so a thread is
   registered on the first registration and unregistered on the last. Tests
   cover thread exit in either order of the copies' destructors, and the
   interplay between the mutex and the OCaml domain lock.
4. **Setup and teardown in the core.** ocaml-interop's
   `ocaml_interop_setup` and `ocaml_interop_teardown` are hidden with the
   rest of each copy, and tearing Boxroot down belongs to the one Boxroot in
   the core.
5. **Symbol hiding on Windows** (MinGW, COFF), and enabling the two-library
   test there.
