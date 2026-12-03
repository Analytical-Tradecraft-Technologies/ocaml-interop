# Per-version C for building Rust once

ocaml-interop's Rust code needs some C that reads OCaml's headers:

- **Boxroot**, which roots OCaml values for `BoxRoot` and for exported
  functions' arguments.
- **`caml_sys_get_domain_state`, which the `ocaml-sys` crate declares**. It
  wraps a macro Rust cannot call. `ocaml-sys` also declares four float
  helpers (`caml_sys_double_val` and friends), but on every supported OCaml
  version their macros are plain 64-bit loads and stores, so ocaml-interop
  does that work in Rust (`src/mlvalues/double.rs`) and this C does not
  define them.
- **`ocaml_interop_runtime_started`**, which ocaml-interop itself declares. It
  reads the runtime's count of running domains, which only OCaml's internal
  headers expose, so `OCamlRuntime::with_domain_lock` can refuse to run before
  the runtime has started. Compiled per version, a future OCaml that changes
  that internal fails to compile this C, instead of every Rust archive
  failing to link or reading the wrong memory.

By default, the build scripts of `ocaml-boxroot-sys`, `ocaml-sys` and
ocaml-interop compile that C with whichever `ocamlopt` they find, so the Rust
build depends on the OCaml version. Built with `default-features = false` and
the `without-ocamlopt` feature, ocaml-interop compiles no C and never runs
`ocamlopt`. The Rust archive then works with every supported OCaml version,
as long as the final link provides this C, compiled for the OCaml version
doing that link.

`c/lib` is a dune library that provides it. It is installed as the opam
package and findlib library `ocaml-interop-c` (`../ocaml-interop-c.opam`), and
this repository's own dune files also call it `ocaml_interop_c`:

| File | Origin |
| --- | --- |
| `boxroot.c`, `boxroot.h`, `ocaml_hooks.c`, `ocaml_hooks.h`, `platform.h` | Boxroot, copied unchanged from the `ocaml-boxroot-sys` 0.4.0 crate (MIT, see `BOXROOT-LICENSE`) |
| `platform.c` | The same, plus `../boxroot-windows.patch`: MinGW has no `posix_memalign`, so Windows uses `_aligned_malloc` and `_aligned_free` |
| `ocaml_sys_helpers.c` | This repository: the `ocaml-sys` helper that ocaml-interop calls, written from its declaration |
| `ocaml_interop_runtime.c` | This repository: `ocaml_interop_runtime_started`. ocaml-interop's build script compiles the same file in a default build |
| `ocaml_interop.h` | This repository: declares the functions above that ocaml-interop's Rust code calls |
| `ocaml_interop_c.ml` | This repository: keeps the C objects in the link (see below) |
| `version_check.ml` | This repository: the core's side of the version check with each library's Rust (see below) |

## Using it

1. Build the Rust crate that OCaml calls as a `staticlib`, depending on
   ocaml-interop with `default-features = false` and the `without-ocamlopt`
   feature. No OCaml is needed for this step, so one archive per platform
   serves every OCaml version.
2. Add `ocaml-interop-c` to the `depends` of the OCaml library's opam file.
   It is not in the opam repository, so pin it from this repository first:
   `opam pin add ocaml-interop-c git+https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop.git`.
3. In the dune library that links that archive, add `ocaml-interop-c` to
   `libraries`. The program only links this C, so no header is installed, and
   the Rust archive declares the functions itself.
4. Run the version check from the library's OCaml code when its module is
   initialised: `ocaml_interop::version_check!(my_library);` in the Rust crate
   defines `my_library_ocaml_interop_check`, which the OCaml code binds with
   `external` and calls before anything else. Until it has passed, the
   library's exported functions panic.

When several such libraries are linked into one program, each depends on the
same package, so the program gets one copy of the C, compiled for its OCaml
version.

The library is linked with `-linkall`, and its module calls a C function that
refers to Boxroot and to `ocaml_interop_runtime_started`. Without that, a
linker that reads static archives once, in order (GNU ld), could leave out the
C, because only the Rust archive, which comes later on the command line, uses
it. `-linkall` is recorded in the installed `.cma` and `.cmxa`, so programs
that use the installed library need no extra flags.

When one program links several libraries that each ship such a Rust archive,
each archive must first hide its copies of Rust std and ocaml-interop, and
this library is the C they share. See `docs/multiple-rust-libraries.md`.

## The version check

Each library's Rust archive carries its own copy of ocaml-interop, from the
release that library was built with, while the program links one copy of this
library, the core. `version_check.ml` registers the core's versions and a
registration function with `Callback.register`, under names that never
change, and each library's Rust reads them at startup through the entry point
above. Either side rejects the other if their ABI versions are incompatible,
and the program then stops with a message naming the library and both sides'
versions. The module is linked because the library is linked with
`-linkall`, and it is initialised before every library that lists
`ocaml-interop-c` in its `libraries`. See "Rust Built Once, and the Version
Check" in `docs/part7-build-and-link-instructions.md`; the frozen values are
listed at the top of `version_check.ml`.

## Rust declarations

ocaml-interop calls this C through `src/c_ffi/generated.rs`, which bindgen
generates from `boxroot.h` and `ocaml_interop.h`. C is linked by symbol name
only, so a Rust declaration that disagreed with the C, say in a return type,
would link and then corrupt memory. Generated declarations cannot drift from
the headers, and the C files include their headers, so the compiler checks
each definition against its declaration.

After changing a declaration in these headers, or calling another of their
functions from Rust (add it to the allowlist in `c/generate-bindings.sh`),
regenerate the file and commit it:

```sh
cargo install --locked bindgen-cli@0.73.2
make bindings
```

bindgen needs libclang; on macOS, set
`LIBCLANG_PATH="$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib"`
if it does not find Xcode's. The script explains how it keeps the output the
same on every platform and OCaml version. The `C bindings` workflow
(`.github/workflows/c-bindings.yml`) reruns it with the pinned bindgen-cli
and libclang, and fails if the committed file differs.

## Updating Boxroot

The C must match the `ocaml-boxroot-sys` version in `Cargo.lock`: a default
build compiles that crate's copy of it, while the Rust declarations are
generated from this one. `c/check-vendored-boxroot.sh` checks this in CI.
After the crate is upgraded, copy its `vendor/boxroot` files into `c/lib`
again, reapply `c/boxroot-windows.patch`, update the version above, and
regenerate the Rust declarations.
