# OCaml-caller tests against a prebuilt Rust archive

A dune project template used by the build-once CI workflow
(`.github/workflows/build-once-platform.yml`). It links a Rust archive that
was built once, without OCaml, into the OCaml-caller test suite, through the
`ocaml_interop_c` library from `c/lib`, the way an application would.

It does not build in place: the workflow copies it to a scratch directory and
adds, before running `dune build --root <dir> --profile release @runtest`:

- `ocaml_rust_caller.ml`, from `testing/ocaml-caller`;
- `ocaml_interop_c/`, a copy of `c/lib`, and `ocaml-interop-c.opam`, the
  package that `c/lib` belongs to;
- `rust/libcallable_rust.a`, the prebuilt archive;
- `rust/native_libs.sexp`, the system libraries the archive needs, from
  rustc's `--print native-static-libs`.

The template's own `panic_exception.ml` makes those tests expect
`Ocaml_interop_c.Rust_panic`, the exception that `c/lib` defines and
registers for Rust panics. The default build in `testing/ocaml-caller`, which
does not link `c/lib`, registers an exception of its own instead.
