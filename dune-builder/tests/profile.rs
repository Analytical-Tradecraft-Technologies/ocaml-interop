//! Tests for building with a non-default dune profile.

mod common;

use common::TempProject;
use ocaml_interop_dune_builder::DuneBuilder;

/// `--profile` changes how dune compiles, not where it writes: the output
/// stays in the `default` build context, `_build/default`, so the builder
/// must read the objects from there. There is no `_build/release` to read,
/// and one left over from elsewhere would hold stale objects.
#[test]
fn release_profile_objects_are_read_from_the_default_context() {
    let project = TempProject::new("release-profile");
    project.write_program(
        "ocaml",
        "(executable (name main) (modes object))\n",
        &["main"],
    );

    let objects = DuneBuilder::new(project.root().join("ocaml"))
        .with_profile("release")
        .build("main.exe.o");

    assert_eq!(objects, vec![project.build_output("ocaml/main.exe.o")]);
}
