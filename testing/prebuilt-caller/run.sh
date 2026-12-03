#!/bin/sh
# Usage: testing/prebuilt-caller/run.sh ARTIFACT_DIR WORK_DIR
#
# Links a prebuilt Rust archive into the OCaml-caller test suite and runs it.
# ARTIFACT_DIR holds what the build-once `rust` job uploads:
# libcallable_rust.a and native-static-libs. WORK_DIR is created from this
# template (and replaced if it exists). Needs dune, alcotest and base for the
# OCaml compiler on PATH.
set -eu

repo=$(cd "$(dirname "$0")/../.." && pwd)
artifacts=$1
work=$2

rm -rf "$work"
mkdir -p "$work"
cp -R "$repo/testing/prebuilt-caller/." "$work/"
cp -R "$repo/c/lib" "$work/ocaml_interop_c"
# c/lib declares the ocaml-interop-c package, which needs its opam file at
# the project root.
cp "$repo/ocaml-interop-c.opam" "$work/"
cp "$repo/testing/ocaml-caller/ocaml_rust_caller.ml" "$work/"
cp "$artifacts/libcallable_rust.a" "$work/rust/"

# native-static-libs is one line of linker flags, e.g. "-lc -lm".
# shellcheck disable=SC2046 # word splitting is intended
set -- $(cat "$artifacts/native-static-libs")
{
  printf '('
  for flag in "$@"; do printf ' %s' "$flag"; done
  printf ' )\n'
} > "$work/rust/native_libs.sexp"

# The release profile keeps compiler warnings from failing the build, as it
# would for an application; the test only has to link and pass.
dune build --root "$work" --profile release @runtest
