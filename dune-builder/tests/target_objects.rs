//! Tests for which object files `DuneBuilder::build` returns for a target.
//!
//! An executable built with `(modes object)` is one complete object,
//! `<name>.exe.o`, holding the OCaml runtime, the program and its foreign
//! stubs. Linking any other object from the same directory alongside it
//! defines symbols twice.

mod common;

use common::TempProject;
use ocaml_interop_dune_builder::DuneBuilder;

/// Building one executable must not return another executable's object that
/// an earlier build left in the same directory: both carry the OCaml runtime
/// and `caml_program`.
#[test]
fn other_executables_objects_are_not_returned() {
    let project = TempProject::new("other-executables");
    project.write_program(
        "ocaml",
        "(executables (names first second) (modes object))\n",
        &["first", "second"],
    );
    let builder = DuneBuilder::new(project.root().join("ocaml"));

    builder.build("second.exe.o");
    let objects = builder.build("first.exe.o");

    assert_eq!(objects, vec![project.build_output("ocaml/first.exe.o")]);
}

/// Dune leaves an executable's compiled foreign stubs next to its
/// `<name>.exe.o`, which already contains them, so they must not be returned.
#[test]
fn foreign_stubs_linked_into_the_target_are_not_returned() {
    let project = TempProject::new("foreign-stubs");
    project.write_program(
        "ocaml",
        "(executable (name main) (modes object)\n (foreign_stubs (language c) (names stubs)))\n",
        &["main"],
    );
    project.write(
        "ocaml/stubs.c",
        "int dune_builder_test_stub(void) { return 0; }\n",
    );

    let objects = DuneBuilder::new(project.root().join("ocaml")).build("main.exe.o");

    assert_eq!(objects, vec![project.build_output("ocaml/main.exe.o")]);
}
