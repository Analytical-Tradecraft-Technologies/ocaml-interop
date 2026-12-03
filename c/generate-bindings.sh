#!/bin/sh
# Regenerates src/c_ffi/generated.rs: the Rust declarations of the C in c/lib
# that ocaml-interop's Rust code calls (Boxroot's functions, from boxroot.h,
# and this repository's, from ocaml_interop.h).
#
# C is linked by symbol name only, so a Rust declaration that disagrees with
# the C definition links anyway and corrupts memory at run time. Generating
# the declarations from the headers that the C is compiled against removes
# that risk, and CI (.github/workflows/c-bindings.yml) reruns this script and
# fails if the committed file differs from its output. See c/README.md.
#
# Requirements:
#   - bindgen-cli $BINDGEN_VERSION on PATH, checked below
#     (cargo install --locked bindgen-cli@$BINDGEN_VERSION)
#   - libclang, found by bindgen (set LIBCLANG_PATH if it is not); CI pins
#     the version it uses
#   - rustfmt, the formatter that `cargo fmt` uses
#   - OCaml's headers: from OCAML_WHERE_PATH if set, else `ocamlc -where`
#
# The output does not depend on the OCaml version or the platform: the OCaml
# types that the declarations use are left for src/c_ffi.rs to define as
# fixed Rust types (see below).

set -eu

BINDGEN_VERSION=0.73.2

root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/src/c_ffi/generated.rs"

installed=$(bindgen --version)
if [ "$installed" != "bindgen $BINDGEN_VERSION" ]; then
  echo "expected bindgen $BINDGEN_VERSION, found: $installed" >&2
  echo "install it with: cargo install --locked bindgen-cli@$BINDGEN_VERSION" >&2
  exit 1
fi

ocaml_where=${OCAML_WHERE_PATH:-$(ocamlc -where)}

# bindgen reads one header, so a temporary one includes both, after the OCaml
# header that they expect to be included first.
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cat > "$tmp/c_ffi.h" <<'EOF'
#define CAML_NAME_SPACE
#include <caml/mlvalues.h>
#include "boxroot.h"
#include "ocaml_interop.h"
EOF

# - Only the functions (and the status code) that ocaml-interop uses are
#   generated, named one by one, so nothing of OCaml's own API is pulled in,
#   and each addition is deliberate. Each function is a linkable symbol:
#   boxroot_create, boxroot_delete and boxroot_modify are C99 `inline`
#   functions, which
#   --generate-inline-functions lets through, and boxroot.c emits an external
#   definition of each (`extern inline`). boxroot_get and boxroot_get_ref are
#   left out: they only read the root's cell, which src/boxroot.rs does
#   without a call, and boxroot_setup_systhreads is `static inline`, so it
#   has no symbol at all.
# - --no-recursive-allowlist keeps out the types that those declarations
#   use, so nothing else from OCaml's headers is generated either. Only
#   Boxroot's `boxroot` and `bxr_private` are added back; src/c_ffi.rs
#   defines the two OCaml types:
#   - `value` as isize. OCaml defines `value` as `long` on Linux and macOS but
#     as `long long` on 64-bit Windows, so translating it would make the
#     output depend on the platform that generated it.
#   - `caml_domain_state` as an opaque type: its fields differ between OCaml
#     versions, and ocaml-interop only tests the pointer for null.
# - Boxroot's status codes are an anonymous enum, which bindgen names
#   `_bindgen_ty_N`, where N counts the anonymous types before it, including
#   those in OCaml's and the system's headers. sed renames it to a name that
#   depends on neither.
# - The headers' comments are not copied: they are written for C, and the
#   code example in boxroot_modify's would become a failing Rust doctest. The
#   headers document each function.
# - ocaml_interop_setup_lock and ocaml_interop_setup_unlock are left out on
#   purpose: only the C takes the setup mutex, so Rust cannot hold it while
#   calling into OCaml.
bindgen "$tmp/c_ffi.h" \
  --output "$out" \
  --generate-inline-functions \
  --allowlist-function 'boxroot_(create|delete|modify|setup|teardown|status|error_string)' \
  --allowlist-function 'ocaml_interop_runtime_started' \
  --allowlist-function 'ocaml_interop_thread_(acquire|release|acquire_count)' \
  --allowlist-function 'ocaml_interop_registered_thread_count' \
  --allowlist-function 'caml_sys_get_domain_state' \
  --allowlist-var 'BOXROOT_RUNNING' \
  --allowlist-type 'boxroot|bxr_private' \
  --no-recursive-allowlist \
  --raw-line 'use super::{caml_domain_state, value};' \
  --no-layout-tests \
  -- \
  -I "$root/c/lib" \
  -I "$ocaml_where"

anonymous=$(grep -o '_bindgen_ty_[0-9]*' "$out" | sort -u)
if [ "$(printf '%s' "$anonymous" | grep -c .)" -ne 1 ]; then
  echo "expected exactly one anonymous type, found: '$anonymous'" >&2
  exit 1
fi
sed "s/$anonymous/boxroot_status_code/g" "$out" > "$tmp/generated.rs"
mv "$tmp/generated.rs" "$out"

rustfmt --edition 2021 "$out"
