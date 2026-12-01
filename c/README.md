# Per-version C for building Rust once

ocaml-interop's Rust code needs some C that reads OCaml's headers:

- **Boxroot**, which roots OCaml values for `BoxRoot` and for exported
  functions' arguments.
- **Five helpers that the `ocaml-sys` crate declares** (`caml_sys_double_val`
  and friends), which wrap macros Rust cannot call.

By default, the build scripts of `ocaml-boxroot-sys` and `ocaml-sys` compile
that C with whichever `ocamlopt` they find, so the Rust build depends on the
OCaml version. Built with `default-features = false` and the
`without-ocamlopt` feature, ocaml-interop compiles no C and never runs
`ocamlopt`. The Rust archive then works with every supported OCaml version,
as long as the final link provides this C, compiled for the OCaml version
doing that link.

`c/lib` is a dune library, `ocaml_interop_c`, that provides it:

| File | Origin |
| --- | --- |
| `boxroot.c`, `boxroot.h`, `ocaml_hooks.c`, `ocaml_hooks.h`, `platform.h` | Boxroot, copied unchanged from the `ocaml-boxroot-sys` 0.4.0 crate (MIT, see `BOXROOT-LICENSE`) |
| `platform.c` | The same, plus `../boxroot-windows.patch`: MinGW has no `posix_memalign`, so Windows uses `_aligned_malloc` and `_aligned_free` |
| `ocaml_sys_helpers.c` | This repository: the `ocaml-sys` helpers, written from their declarations |
| `ocaml_interop_c.ml` | This repository: keeps the C objects in the link (see below) |

## Using it

1. Build the Rust crate that OCaml calls as a `staticlib`, depending on
   ocaml-interop with `default-features = false` and the `without-ocamlopt`
   feature. No OCaml is needed for this step, so one archive per platform
   serves every OCaml version.
2. In the dune library that links that archive, add `ocaml_interop_c` to
   `libraries`.

The library is linked with `-linkall`, and its module calls a C function that
refers to Boxroot. Without that, a linker that reads static archives once, in
order (GNU ld), could leave out the C, because only the Rust archive, which
comes later on the command line, uses it.

## Updating Boxroot

The C must match the `ocaml-boxroot-sys` version in `Cargo.lock`, because the
Rust declarations come from that crate. `c/check-vendored-boxroot.sh` checks
this in CI. After the crate is upgraded, copy its `vendor/boxroot` files into
`c/lib` again, reapply `c/boxroot-windows.patch`, and update the version
above.
