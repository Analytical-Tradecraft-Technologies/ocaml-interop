//! Tests of the library's side of the version check with made-up versions,
//! and of its agreement with the core from the same release.

use super::*;

/// Shorthand for an ABI version.
const fn abi(major: u32, minor: u32) -> AbiVersion {
    AbiVersion { major, minor }
}

/// A library with ABI 3.0 that accepts cores with ABI 2.1 or a later 2.x.
const LIBRARY: LibraryVersions = LibraryVersions {
    crate_version: "9.8.7",
    abi: abi(3, 0),
    min_core_abi: abi(2, 1),
};

/// A core with ABI `core_abi` that accepts libraries with ABI 2.3 or a later
/// 2.x.
fn core(core_abi: AbiVersion) -> CoreVersions {
    CoreVersions {
        version: "1.2.3".to_owned(),
        abi: core_abi,
        min_library_abi: abi(2, 3),
    }
}

#[test]
fn requirements_need_the_same_major_and_at_least_the_minor() {
    let required = abi(2, 1);
    assert!(required.is_met_by(abi(2, 1)));
    assert!(required.is_met_by(abi(2, 7)));
    assert!(!required.is_met_by(abi(2, 0)));
    assert!(!required.is_met_by(abi(1, 9)));
    assert!(!required.is_met_by(abi(3, 1)));
}

#[test]
fn abi_versions_display_as_major_dot_minor() {
    assert_eq!(abi(12, 3).to_string(), "12.3");
}

#[test]
fn a_core_that_meets_the_requirement_is_registered_with() {
    for core_abi in [abi(2, 1), abi(2, 5)] {
        assert_eq!(
            judge_core("lib", &LIBRARY, Some(&core(core_abi)), true),
            Verdict::Register
        );
    }
}

/// The library's rejection uses the same frozen message as the core's: the
/// literal is the one c/test/version_check/test_version_check.ml expects from
/// the core for a library and core with these versions, except for the core's
/// ABI and the side that rejects.
#[test]
fn a_core_with_an_older_minor_is_rejected_by_the_library() {
    assert_eq!(
        judge_core("lib", &LIBRARY, Some(&core(abi(2, 0))), true),
        Verdict::Reject(
            "ocaml-interop version check failed for library lib: the library \
             (ocaml-interop 9.8.7, ABI 3.0) needs core ABI 2.1 or a later 2.x; \
             the core (ocaml-interop-c 1.2.3, ABI 2.0) needs library ABI 2.3 or a \
             later 2.x; rejected by the library"
                .to_owned()
        )
    );
}

#[test]
fn a_core_with_another_major_is_rejected_by_the_library() {
    for core_abi in [abi(1, 9), abi(3, 1)] {
        assert!(matches!(
            judge_core("lib", &LIBRARY, Some(&core(core_abi)), false),
            Verdict::Reject(message) if message.ends_with("rejected by the library")
        ));
    }
}

#[test]
fn a_missing_core_is_rejected_only_when_required() {
    assert_eq!(judge_core("lib", &LIBRARY, None, false), Verdict::NoCore);
    assert_eq!(
        judge_core("lib", &LIBRARY, None, true),
        Verdict::Reject(
            "ocaml-interop version check failed for library lib: the library \
             (ocaml-interop 9.8.7, ABI 3.0) needs core ABI 2.1 or a later 2.x; \
             no ocaml-interop-c core was initialised before it: the library must \
             list ocaml-interop-c in its dune libraries"
                .to_owned()
        )
    );
}

#[test]
fn negative_or_oversized_core_versions_are_invalid() {
    assert_eq!(abi_from_ocaml("ABI version", 1, 2), Ok(abi(1, 2)));
    assert!(abi_from_ocaml("ABI version", -1, 0).is_err());
    assert!(abi_from_ocaml("ABI version", 1, i64::from(u32::MAX) + 1).is_err());
}

/// The core's module, whose versions are checked against this copy's.
const CORE_SOURCE: &str = include_str!("../../c/lib/version_check.ml");

/// The right-hand side of the core's top-level `let <name> = ...` line.
fn core_definition(name: &str) -> &'static str {
    let prefix = format!("let {name} = ");
    CORE_SOURCE
        .lines()
        .find_map(|line| line.strip_prefix(prefix.as_str()))
        .unwrap_or_else(|| panic!("c/lib/version_check.ml defines no `{name}`"))
}

/// Parses the core's `(major, minor)` definition of `name`.
fn core_abi_definition(name: &str) -> AbiVersion {
    let definition = core_definition(name);
    let parsed = definition
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .and_then(|pair| pair.split_once(", "))
        .and_then(|(major, minor)| Some(abi(major.parse().ok()?, minor.parse().ok()?)));
    parsed.unwrap_or_else(|| panic!("`{name}` is not a `(major, minor)` pair: {definition}"))
}

/// The core and this copy come from the same release, so they advertise the
/// same versions and accept each other.
#[test]
fn the_core_from_this_release_matches_this_copy() {
    assert_eq!(
        core_definition("version"),
        format!("\"{CRATE_VERSION}\""),
        "c/lib/version_check.ml's version must be the crate's"
    );
    let core_abi = core_abi_definition("abi");
    let min_library_abi = core_abi_definition("min_library_abi");
    assert_eq!(core_abi, LIBRARY_ABI, "the core's ABI must be this copy's");
    assert!(MIN_CORE_ABI.is_met_by(core_abi));
    assert!(min_library_abi.is_met_by(LIBRARY_ABI));
}

/// Each side's minimum has that side's own major version, as the
/// documentation of both promises.
#[test]
fn minimums_keep_their_own_major_version() {
    assert_eq!(MIN_CORE_ABI.major, LIBRARY_ABI.major);
    assert_eq!(
        core_abi_definition("min_library_abi").major,
        LIBRARY_ABI.major
    );
}
