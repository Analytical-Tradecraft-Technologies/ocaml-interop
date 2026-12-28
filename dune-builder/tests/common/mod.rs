//! Helpers shared by the dune-builder integration tests.
//!
//! The tests build real dune projects through `DuneBuilder`'s default
//! invocation, so they need `opam` with `dune` installed in its current switch.
//!
//! Each integration test crate compiles its own copy of this module and uses
//! only part of it.
#![allow(dead_code)]

use std::{
    fs,
    path::{Path, PathBuf},
};

/// A dune project in a fresh temporary directory, removed when dropped.
///
/// The directory sits under the system temporary directory, outside this
/// repository, so neither `DuneBuilder` nor dune can resolve the repository's
/// own `dune-project` as the project root.
pub struct TempProject {
    /// Absolute path of the project root, the directory holding `dune-project`.
    root: PathBuf,
}

impl TempProject {
    /// Creates a dune project containing only a `dune-project` file.
    ///
    /// The directory name includes `name` and the process id, so each test
    /// must pass a distinct `name`; tests run in parallel threads of one
    /// process. A directory left behind by an earlier, aborted run of the
    /// same process id is replaced.
    pub fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "ocaml-interop-dune-builder-{}-{}",
            name,
            std::process::id()
        ));
        if root.exists() {
            fs::remove_dir_all(&root).expect("failed to remove a stale test project");
        }
        fs::create_dir_all(&root).expect("failed to create the test project directory");
        // Match DuneBuilder even when the temporary directory is a symlink.
        let root = root
            .canonicalize()
            .expect("failed to resolve the test project");
        let project = Self { root };
        project.write("dune-project", "(lang dune 3.0)\n");
        project
    }

    /// Returns the project root, the directory holding `dune-project`.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Writes `contents` to `relative_path` under the project root, creating
    /// any missing parent directories.
    pub fn write<P: AsRef<Path>>(&self, relative_path: P, contents: &str) {
        let path = self.root.join(relative_path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("failed to create a test source directory");
        }
        fs::write(&path, contents).expect("failed to write a test source file");
    }

    /// Writes an OCaml program to `dir`, relative to the project root: a
    /// `dune` file holding `stanza`, and for each name in `modules` a source
    /// file `<name>.ml` whose program does nothing.
    pub fn write_program(&self, dir: &str, stanza: &str, modules: &[&str]) {
        let dir = Path::new(dir);
        self.write(dir.join("dune"), stanza);
        for module in modules {
            self.write(dir.join(format!("{module}.ml")), "let () = ()\n");
        }
    }

    /// Returns where dune writes `relative_path`, a path relative to the
    /// project root, in its default build context.
    pub fn build_output(&self, relative_path: &str) -> PathBuf {
        self.root.join("_build").join("default").join(relative_path)
    }
}

impl Drop for TempProject {
    /// Removes the project directory. Failure is ignored so that a cleanup
    /// error never replaces the result of the test that owned the project.
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
