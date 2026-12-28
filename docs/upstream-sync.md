# Reviewing changes from upstream

Reviewed through `9d46036f86851445ae89dbcc6e8f6affa7ae6a1e` on `tizoc/ocaml-interop` master.

ATT uses a [squash merge queue](https://docs.github.com/en/pull-requests/reference/pull-request-merges#squashing-and-merging-a-long-running-branch).
A squash creates a new commit. Ported changes can therefore still appear
in GitHub’s behind count. Use the reviewed revision above to find new work.
It covers decisions to keep ATT behavior as well as changes taken from upstream.

## Next review

Fetch by URL so this operation creates no upstream push remote. Run these
commands in an ATT checkout with the full history.

```sh
reviewed=$(sed -n 's/^Reviewed through `\([0-9a-f]*\)`.*/\1/p' docs/upstream-sync.md)
git fetch --no-tags https://github.com/tizoc/ocaml-interop.git refs/heads/master &&
tip=$(git rev-parse FETCH_HEAD) &&
git merge-base --is-ancestor "$reviewed" "$tip" &&
git log --first-parent --reverse --format='%H %s' "$reviewed..$tip"
```

If the ancestry check fails, inspect the changed history before moving the
marker. For each entry, compare `git diff "$commit^1" "$commit"` with ATT’s
current implementation. A merge entry represents the entire upstream PR.
Review direct commits individually, grouping follow-ups only when they
complete the same change.

Start each port in a worktree from current ATT master or the preceding
branch in the stack. Record the full source IDs in the PR body and retain
a decision for each entry here. Push only to the ATT fork. Land the marker
update last so a partial stack cannot hide outstanding work on master.

## After a parent PR is squashed

1. Before squashing a parent, record its tip and the tip of the child.
   Keep the parent branch available until the child has a new base.
2. After the squash, fetch ATT master. Work on just the next child branch.
   Use the common ancestor of the saved tips as the original base. This
   accounts for any earlier update to the parent after the child branched.
3. When master has exactly the original base tree, the following procedure
   creates a signed local merge that preserves the entire child tree. It
   needs Git with `merge-tree --merge-base`. Set `parent_tip` and `child_tip`
   to the saved commit IDs. Start in a clean worktree on the child with
   `origin` pointing at ATT.

```sh
(
  set -eu
  test -z "$(git status --porcelain)"
  test "$(git rev-parse HEAD)" = "${child_tip:?}"
  git fetch origin master
  master=$(git rev-parse origin/master)
  old_base=$(git merge-base "${parent_tip:?}" "$child_tip")
  git diff --exit-code "$old_base" "$master"
  tree=$(git merge-tree --write-tree --merge-base="$old_base" "$child_tip" "$master")
  git diff --exit-code "$child_tip" "$tree"
  update=$(git commit-tree -S "$tree" -p "$child_tip" -p "$master" \
    -m "Refresh the PR base after the preceding squash")
  git merge --ff-only "$update"
  git diff --stat "$master"...HEAD
)
```

If the trees differ, stop and account for any additional changes on master.
Compare the saved base-to-child diff with the local update. Once it matches,
retarget the child PR to ATT master **before** pushing the update to its ATT
branch. Changing the base alone did not start the full workflows on PR 55.
A push to the branch while the PR targets master starts those checks.

Check the final diff on GitHub and wait for the master checks before the next
squash. The original child tip remains in history, so later PRs retain their
individual diffs without a force push.

## Decisions since the fork

ATT already includes the 43 upstream PRs through `9f941c63b8a9dcd652c6535da196f48d7a4dcc75`.
The next two merges account for 42 and 7 branch commits plus the merge
commits themselves. The other 26 entries are direct commits. Rows are in
upstream first-parent order. Repeated ATT PRs group related changes.

| Upstream commit | ATT PR | Decision |
| --- | --- | --- |
| `e810a839afc370f0cf3490e777fcd75dfcdb7324` | [55](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/55) | Upstream PR 73. Port the runtime, callback, layout and conversion fixes while retaining ATT’s shared C runtime, ABI checks and teardown. |
| `b0c2e1c918eec24f976b4c1d37455af14e1eaf4c` | [56](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/56) | Upstream PR 74. Generate bindings and bytecode wrappers. Keep ATT’s prebuilt tests and leave out the unrelated Dune lock retry. |
| `fce18240b28918b600c6232af926c45570d859d2` | [57](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/57) | Check docs.rs builds for all five library crates, including the inspector and binding generator. |
| `059c56ae534e31bdfdf1f78004b082c7f55734fb` | [58](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/58) | Complete crate metadata and document breaking changes under Unreleased. Keep the example crate unpublished. |
| `8755c8d91d47184fd2a94e88c1bb754a6024cc5d` | — | Skip the 0.13.0 release. ATT ships a different set of changes and versions its crates separately. |
| `5c58147688d214407132a4e363f27dcbcb8e66f4` | — | Already covered. ATT’s macOS build creates `$CARGO_HOME` before writing `config.toml`. |
| `d271337033b69d3fedd4f19583e67ea62a0722da` | — | Already covered by [ATT 30](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/30). Named closure lookup handles infix closures from mutually recursive functions. |
| `725fab79ee8f0f5f22418efea0be1d8e71c208ab` | [65](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/65) | Let idle registered workers exit after shutdown. Workers using separately linked copies still need to finish before shutdown. |
| `65f5d8583897c9e0d42721f388006bb9b27df7be` | [59](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/59) | Reject OCaml integers outside the `i32` range instead of silently truncating them. |
| `48f1c97d937fbc9fb4be08e8a2e70438a264cd4a` | [60](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/60) | Show float array elements and preserve ATT’s string, sharing and cycle handling in the inspector. |
| `4c9c5039ef276872821c547bccb7e0370ac95357` | [63](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/63) | Preserve export attributes, accept qualified paths and unnamed parameters, and reject symbol renaming that would break the OCaml declaration. |
| `0775001108e4cc3379472c4e778514ed16ad66f2` | [69](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/69) | Compute polymorphic variant tags at compile time using the same algorithm as the binding generator. |
| `660e7b69f5a5a6cd345b1b08a2303fff8ac51586` | [71](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/71) | Add checked `isize` and slice conversions, fallible UTF-8 access and guidance for shared memory. |
| `66cdf4a609aadba033d0dcf1c748ade07c39d050` | [64](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/64) | Provide `OCamlType` and generate matching `.ml` and `.mli` declarations. |
| `afeff0067c96adb1b87f1759012288d266277e5f` | — | Keep the five public fixed-arity function aliases. Removing them would break consumers with no runtime benefit. |
| `5c0fd7497bcbaacd13bc3d04cbda91cbbcf4d2b4` | [67](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/67) | Create empty lists without a runtime borrow. Keep `nil(cr)` for compatibility. |
| `e250b41251fe949de4aa263c19afab03ce602bb5` | [68](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/68) | Store immediate values inline while retaining ATT’s shutdown guard for heap roots. |
| `c8e840215ddd8df3e1d6cfdb698db944770565e1` | [63](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/63) | Propagate lint allowances to generated wrappers along with the other export attributes. |
| `6fffc6d364036c86123d7c8fbf754dd0089d072b` | [72](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/72) | Reuse one element root when constructing lists. Test mixed values across compaction. |
| `59e228b0e40869a0bed8e9206512cb5d752c472b` | [69](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/69) | Match on constant tags so Rust can flag duplicate patterns within a representation. |
| `5b695da9cba1d63b3ba89a2333d9ecd5ff417ebc` | [60](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/60) | Reject invalid OCaml string padding before the inspector decodes the bytes. |
| `9bc47a1a0263b74cd9c69be43af35c04b931df28` | [66](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/66) | Declare that raising a Rust panic in OCaml diverges. Retain the fallback abort and `noalloc` handling. |
| `41b80e051ac8bfaf2bc4b4b52fed40d3908555c7` | [64](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/64) | Introduce the `OCamlType` shortcut in the README together with its implementation. |
| `4eac5fb86ec1e91aa912574266ce7f7cd09918c2` | [70](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/70) | Use `syn::Error` throughout the derives, preserving source locations and diagnostics. |
| `f9029c7a1a1656d0a198dfe77794198d1b586b00` | [61](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/61) | Avoid a `caml_startup` link dependency when the host starts OCaml. Preserve ATT’s opt-outs. |
| `deafaf9db1915a7fe8e31fe22f062fdfb75767f3` | [62](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/62) | Check for an active OCaml host through ATT’s C helper before attempting runtime startup. |
| `88ce16cdfa960c8cb16831337043562d797226a9` | [73](https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop/pull/73) | Update examples and guides to use current type mappings and direct calls. Preserve ATT’s caller tests. |
| `9d46036f86851445ae89dbcc6e8f6affa7ae6a1e` | — | Skip the 0.13.1 release metadata. The relevant guide corrections are included in ATT 73. |
