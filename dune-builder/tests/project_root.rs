//! Tests for how `DuneBuilder` locates the dune project root.

mod common;

use common::TempProject;
use ocaml_interop_dune_builder::DuneBuilder;

/// A dune stanza building `main.ml` into one complete object, `main.exe.o`.
const MAIN_OBJECT: &str = "(executable (name main) (modes object))\n";

/// Builds `main.exe.o` from `source_dir` in a fresh project whose root holds
/// `dune-project` and which also holds each file in `markers` (such as a
/// nested `dune-project` or `dune-workspace`), then asserts that the object
/// is read from `expected_object`. Paths are relative to the project root.
fn assert_object_read_from(name: &str, markers: &[&str], source_dir: &str, expected_object: &str) {
    let project = TempProject::new(name);
    for marker in markers {
        project.write(marker, "(lang dune 3.0)\n");
    }
    project.write_program(source_dir, MAIN_OBJECT, &["main"]);

    let objects = DuneBuilder::new(project.root().join(source_dir)).build("main.exe.o");

    assert_eq!(objects, vec![project.root().join(expected_object)]);
}

/// A source directory that itself holds `dune-project` is the project root:
/// the search must check the given directory, not only its ancestors. The
/// test project lives outside any other dune project, so a search that starts
/// at the parent finds nothing and `DuneBuilder::new` panics.
#[test]
fn source_directory_holding_dune_project_is_the_root() {
    assert_object_read_from("project-root", &[], "", "_build/default/main.exe.o");
}

/// When the source directory's `dune-project` is nested inside another dune
/// project, dune roots the build at the outer project and writes the objects
/// under the outer `_build`, so the builder must resolve the same root rather
/// than the nearest `dune-project`.
#[test]
fn nested_dune_project_builds_under_the_outermost_root() {
    assert_object_read_from(
        "nested-project-root",
        &["inner/dune-project"],
        "inner",
        "_build/default/inner/main.exe.o",
    );
}

/// A `dune-workspace` file takes precedence over `dune-project` files: dune
/// roots the build at the outermost directory holding one, even when an outer
/// `dune-project` encloses it, and the builder must pick the same root.
#[test]
fn workspace_file_takes_precedence_over_outer_project() {
    assert_object_read_from(
        "workspace-root",
        &["inner/dune-project", "inner/dune-workspace"],
        "inner/src",
        "inner/_build/default/src/main.exe.o",
    );
}

/// A Rust crate can build OCaml sources from a sibling directory. Dune sees
/// the resolved path, so the target under _build must use it too.
#[test]
fn path_with_parent_components_resolves_before_building() {
    assert_object_read_from(
        "parent-components",
        &["rust/dune-project"],
        "rust/../ocaml",
        "_build/default/ocaml/main.exe.o",
    );
}
