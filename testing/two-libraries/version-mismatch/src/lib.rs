//! The Rust of the version-mismatch test: version checks for one library that
//! advertise made-up versions, so the real core rejects it or it rejects the
//! core, and one exported function that refuses to run until a check passes.
//!
//! The made-up versions are derived from this copy's own, which equal the
//! core's (a unit test in ocaml-interop checks that), so the test keeps
//! working as the ABI version changes.

use ocaml_interop::abi::{AbiVersion, CRATE_VERSION, LIBRARY_ABI, MIN_CORE_ABI};
use ocaml_interop::internal::{run_version_check, LibraryVersions};
use ocaml_interop::{OCaml, OCamlInt, OCamlRuntime, RawOCaml, ToOCaml};

/// The library name every check reports.
const LIBRARY: &str = "version_mismatch";

/// Runs the version check for [`LIBRARY`], advertising ABI version `abi` and
/// accepting cores with ABI `min_core_abi` or a later minor version. Returns
/// OCaml's `()`, or raises `Failure` if either side rejects the other.
///
/// # Safety
///
/// Must be called from OCaml, through an `external`, like the entry point
/// that `ocaml_interop::version_check!` defines.
unsafe fn check_with(abi: AbiVersion, min_core_abi: AbiVersion) -> RawOCaml {
    let versions = LibraryVersions {
        crate_version: CRATE_VERSION,
        abi,
        min_core_abi,
    };
    run_version_check(LIBRARY, &versions)
}

/// The ABI version after this copy's major version.
const NEXT_MAJOR: AbiVersion = AbiVersion {
    major: LIBRARY_ABI.major + 1,
    minor: 0,
};

/// The ABI version after this copy's own, with the same major version.
const NEXT_MINOR: AbiVersion = AbiVersion {
    major: LIBRARY_ABI.major,
    minor: LIBRARY_ABI.minor + 1,
};

/// The versions this copy really advertises, which the core accepts.
#[no_mangle]
pub extern "C" fn version_mismatch_check_compatible(_unit: RawOCaml) -> RawOCaml {
    unsafe { check_with(LIBRARY_ABI, MIN_CORE_ABI) }
}

/// A library with the next major ABI version, which still accepts the core:
/// the core rejects it.
#[no_mangle]
pub extern "C" fn version_mismatch_check_newer_library_major(_unit: RawOCaml) -> RawOCaml {
    unsafe { check_with(NEXT_MAJOR, MIN_CORE_ABI) }
}

/// A library that needs a newer minor version of the core than the one
/// linked: the library rejects the core.
#[no_mangle]
pub extern "C" fn version_mismatch_check_needs_newer_core_minor(_unit: RawOCaml) -> RawOCaml {
    unsafe { check_with(LIBRARY_ABI, NEXT_MINOR) }
}

/// A library that needs the next major version of the core: the library
/// rejects the core.
#[no_mangle]
pub extern "C" fn version_mismatch_check_needs_other_core_major(_unit: RawOCaml) -> RawOCaml {
    unsafe { check_with(LIBRARY_ABI, NEXT_MAJOR) }
}

/// An ordinary exported function, which panics until one of the checks above
/// has passed, and then returns 42.
#[ocaml_interop::export]
pub fn version_mismatch_answer(cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<OCamlInt> {
    42_i64.to_ocaml(cr)
}
