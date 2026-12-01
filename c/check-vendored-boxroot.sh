#!/bin/sh
# Fails if c/lib's copy of Boxroot differs from the ocaml-boxroot-sys crate
# version that Cargo.lock selects, other than by c/boxroot-windows.patch.
#
# The Rust side of Boxroot comes from that crate, so the C compiled from c/lib
# must be the same release. Run from the repository root; needs cargo, jq,
# and patch.
set -eu

crate_dir=$(cargo metadata --locked --format-version 1 |
  jq -r '.packages[] | select(.name == "ocaml-boxroot-sys") | .manifest_path' |
  xargs dirname)
upstream="$crate_dir/vendor/boxroot"
echo "Comparing c/lib with $upstream"

status=0
for file in boxroot.c boxroot.h ocaml_hooks.c ocaml_hooks.h platform.h; do
  if ! cmp -s "$upstream/$file" "c/lib/$file"; then
    echo "c/lib/$file differs from $upstream/$file" >&2
    status=1
  fi
done

patched=$(mktemp)
trap 'rm -f "$patched"' EXIT
cp "$upstream/platform.c" "$patched"
patch --quiet "$patched" < c/boxroot-windows.patch
if ! cmp -s "$patched" c/lib/platform.c; then
  echo "c/lib/platform.c is not upstream platform.c plus c/boxroot-windows.patch" >&2
  status=1
fi

if [ "$status" -ne 0 ]; then
  echo "Re-copy Boxroot from the crate above and reapply c/boxroot-windows.patch." >&2
fi
exit "$status"
