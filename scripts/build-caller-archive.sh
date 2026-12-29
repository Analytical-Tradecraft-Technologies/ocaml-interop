#!/usr/bin/env bash
# Build the OCaml-caller static library before installing OCaml. The link
# test consumes both the archive and its native linker flags from dist/.
set -euo pipefail

if command -v ocamlopt; then
  echo "ocamlopt is on PATH, but this job must build without OCaml" >&2
  exit 1
fi

set --
archive_dir=target/release
if [[ -n "${RUST_TARGET:-}" ]]; then
  set -- --target "$RUST_TARGET"
  archive_dir="target/$RUST_TARGET/release"
fi

# --color never: the setup action turns colour on for every cargo
# command, and the native-static-libs line read below must be plain.
cargo rustc --color never --locked --release -p callable_rust --lib --crate-type staticlib \
  --no-default-features --features ocaml-interop/without-ocamlopt \
  "$@" \
  -- --print native-static-libs 2>&1 | tee "$RUNNER_TEMP/rustc.log"

mkdir dist
cp "$archive_dir/libcallable_rust.a" dist/
# The system libraries the archive needs at the final link.
sed -n 's/.*native-static-libs: //p' "$RUNNER_TEMP/rustc.log" | head -n 1 \
  > dist/native-static-libs
test -s dist/native-static-libs
if grep -q "$(printf '\033')" dist/native-static-libs; then
  echo "native-static-libs contains terminal escape codes" >&2
  exit 1
fi
ls -l dist
cat dist/native-static-libs
