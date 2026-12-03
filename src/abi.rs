//! The two-way version check between this copy of ocaml-interop and the shared
//! core, the `ocaml-interop-c` library (`c/lib`).
//!
//! A Rust archive built with `default-features = false` and the
//! `without-ocamlopt` feature carries its own copy of ocaml-interop, from
//! whichever release its library was built with, but relies on the C and the
//! OCaml in the core, which the program links once. Nothing checks at build or
//! link time that the two agree, so the library checks when the program
//! starts: [`version_check!`](crate::version_check) defines an entry point
//! that the library's OCaml code calls while its module is initialised.
//!
//! Each side advertises its ABI version, which changes only when the contract
//! between a copy and the core changes, and the oldest ABI version of the
//! other side that it accepts. The copy reads the core's versions and rejects
//! a core that does not meet [`MIN_CORE_ABI`]; the core then rejects a
//! library that does not meet its own minimum. A rejection raises `Failure`
//! from the library's module initialisation, which stops the program with a
//! message naming the library and both sides' versions and requirements.
//!
//! # Frozen interface
//!
//! Every past and future release of ocaml-interop and of the core takes part
//! in this check, so its parts never change:
//!
//! - the entry point `<library>_ocaml_interop_check : unit -> unit` that
//!   [`version_check!`](crate::version_check) defines;
//! - the values the core registers with `Callback.register`, which
//!   `c/lib/version_check.ml` lists with their types:
//!   `"ocaml_interop.core.abi"`, `"ocaml_interop.core.register"` and
//!   `"ocaml_interop.core.libraries"`;
//! - the rejection message, which either side may format: one line naming
//!   the library, its crate version, both sides' ABI versions and
//!   requirements, and the side that rejected;
//! - the meaning of the versions: two ABI versions are compatible when their
//!   major versions are equal and the minor version is at least the one
//!   required.
//!
//! # A check that never ran
//!
//! With the `without-ocamlopt` feature, every function exported with
//! [`#[ocaml_interop::export]`](crate::export) checks on entry that this
//! copy's check has passed, and panics otherwise, which raises an exception in
//! OCaml (or aborts, for `noalloc` and `no_panic_catch` functions), so a
//! library that forgot to call its check fails on its first call instead of
//! running against a core nobody checked. The check costs one atomic load.
//! Without that feature the Rust archive bundles its own C and usually runs
//! with no core, so nothing is enforced; the check may still be called, and
//! then passes when no core is linked and checks the core when one is.

use std::ffi::CStr;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::closure::OCamlClosure;
use crate::mlvalues::{RawOCaml, UNIT};
use crate::{BoxRoot, OCaml, OCamlInt, OCamlRuntime, ToOCaml};

/// An ABI version: the version of the contract between a Rust copy of
/// ocaml-interop and the core.
///
/// A new minor version only adds to the contract, so a side that requires
/// `major.minor` works with any later minor version of the same major
/// version. A new major version changes or removes part of it, so different
/// major versions never work together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbiVersion {
    /// Changes when the contract changes incompatibly.
    pub major: u32,
    /// Changes when the contract gains something, compatibly.
    pub minor: u32,
}

impl AbiVersion {
    /// Whether `peer` meets this requirement: the same major version, and at
    /// least this minor version.
    pub const fn is_met_by(self, peer: AbiVersion) -> bool {
        peer.major == self.major && peer.minor >= self.minor
    }
}

impl fmt::Display for AbiVersion {
    /// Formats the version as `major.minor`, as the rejection message does.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// The ABI version of this copy of ocaml-interop.
///
/// It equals the ABI version of the core from the same release
/// (`c/lib/version_check.ml`), which a test checks.
pub const LIBRARY_ABI: AbiVersion = AbiVersion { major: 1, minor: 0 };

/// The oldest core ABI version this copy works with. Its major version is
/// always [`LIBRARY_ABI`]'s; its minor version rises when this copy starts to
/// rely on something a core gained in that minor version.
pub const MIN_CORE_ABI: AbiVersion = AbiVersion { major: 1, minor: 0 };

/// This copy's crate version, which the rejection message names.
pub const CRATE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Frozen name of the core's versions: `(version, abi_major, abi_minor,
/// min_library_major, min_library_minor)`.
const CORE_ABI_NAME: &CStr = c"ocaml_interop.core.abi";

/// Frozen name of the core's registration function; see
/// `c/lib/version_check.ml`.
const CORE_REGISTER_NAME: &str = "ocaml_interop.core.register";

/// What a library advertises: its copy's crate version, ABI version, and the
/// oldest core ABI version it accepts.
///
/// [`version_check!`](crate::version_check) uses [`THIS_LIBRARY`]. Other
/// values only make sense for testing the check itself.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LibraryVersions {
    pub crate_version: &'static str,
    pub abi: AbiVersion,
    pub min_core_abi: AbiVersion,
}

/// The versions this copy of ocaml-interop advertises.
#[doc(hidden)]
pub const THIS_LIBRARY: LibraryVersions = LibraryVersions {
    crate_version: CRATE_VERSION,
    abi: LIBRARY_ABI,
    min_core_abi: MIN_CORE_ABI,
};

/// What the core advertises under [`CORE_ABI_NAME`].
#[derive(Clone, Debug, PartialEq, Eq)]
struct CoreVersions {
    version: String,
    abi: AbiVersion,
    min_library_abi: AbiVersion,
}

/// The library's half of every message: its name, versions and requirement.
fn library_description(library: &str, versions: &LibraryVersions) -> String {
    format!(
        "ocaml-interop version check failed for library {library}: the library \
         (ocaml-interop {}, ABI {}) needs core ABI {} or a later {}.x",
        versions.crate_version, versions.abi, versions.min_core_abi, versions.min_core_abi.major
    )
}

/// The frozen rejection message for a library that rejects `core`. The core
/// formats the same message in OCaml, ending in `rejected by the core`
/// instead, when it is the side that rejects (`rejection` in
/// `c/lib/version_check.ml`).
fn rejection_message(library: &str, versions: &LibraryVersions, core: &CoreVersions) -> String {
    format!(
        "{}; the core (ocaml-interop-c {}, ABI {}) needs library ABI {} or a later {}.x; \
         rejected by the library",
        library_description(library, versions),
        core.version,
        core.abi,
        core.min_library_abi,
        core.min_library_abi.major
    )
}

/// The message for a `without-ocamlopt` library that finds no core.
fn missing_core_message(library: &str, versions: &LibraryVersions) -> String {
    format!(
        "{}; no ocaml-interop-c core was initialised before it: the library must list \
         ocaml-interop-c in its dune libraries",
        library_description(library, versions)
    )
}

/// The library's decision on the core it found.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// The library accepts the core and registers with it.
    Register,
    /// No core is linked, and the library does not need one.
    NoCore,
    /// The library stops the program with this message.
    Reject(String),
}

/// The library's decision on `core`, the core's versions if one is linked.
/// `core_required` is whether the library needs a core, as one built with
/// `without-ocamlopt` does for its C.
fn judge_core(
    library: &str,
    versions: &LibraryVersions,
    core: Option<&CoreVersions>,
    core_required: bool,
) -> Verdict {
    match core {
        None if core_required => Verdict::Reject(missing_core_message(library, versions)),
        None => Verdict::NoCore,
        Some(core) if versions.min_core_abi.is_met_by(core.abi) => Verdict::Register,
        Some(core) => Verdict::Reject(rejection_message(library, versions, core)),
    }
}

/// Converts an ABI version from the core's OCaml ints, or explains why it
/// cannot.
fn abi_from_ocaml(what: &str, major: i64, minor: i64) -> Result<AbiVersion, String> {
    match (u32::try_from(major), u32::try_from(minor)) {
        (Ok(major), Ok(minor)) => Ok(AbiVersion { major, minor }),
        _ => Err(format!(
            "ocaml-interop: the ocaml-interop-c core advertises an invalid {what}: {major}.{minor}"
        )),
    }
}

/// Whether this copy's check has passed. Set once, by [`run_version_check`].
static VERSION_CHECKED: AtomicBool = AtomicBool::new(false);

/// Panics unless this copy's version check has passed, in a build with the
/// `without-ocamlopt` feature; does nothing in other builds. Every exported
/// function calls it on entry, through `ExportRuntime::recover`.
#[inline(always)]
pub(crate) fn assert_version_checked() {
    #[cfg(feature = "without-ocamlopt")]
    if !VERSION_CHECKED.load(Ordering::Acquire) {
        version_not_checked();
    }
}

/// The slow path of [`assert_version_checked`], kept out of line so that the
/// check inlined into every exported function stays one load and a branch.
#[cfg(feature = "without-ocamlopt")]
#[cold]
#[inline(never)]
fn version_not_checked() -> ! {
    panic!(
        "ocaml-interop: a Rust function was called before its library ran the ocaml-interop \
         version check; the library's OCaml code must call the <library>_ocaml_interop_check \
         entry point that ocaml_interop::version_check! defines when its module is \
         initialised, before calling any other function of the library"
    )
}

/// Reads the core's versions, or `None` if no core has registered them.
///
/// # Safety
///
/// The calling thread must hold the OCaml runtime lock.
unsafe fn read_core(cr: &OCamlRuntime) -> Result<Option<CoreVersions>, String> {
    let slot = ocaml_sys::caml_named_value(CORE_ABI_NAME.as_ptr());
    if slot.is_null() {
        return Ok(None);
    }
    let advertised: OCaml<(String, OCamlInt, OCamlInt, OCamlInt, OCamlInt)> = OCaml::new(cr, *slot);
    let (version, major, minor, min_major, min_minor): (String, i64, i64, i64, i64) =
        advertised.to_rust();
    Ok(Some(CoreVersions {
        version,
        abi: abi_from_ocaml("ABI version", major, minor)?,
        min_library_abi: abi_from_ocaml("minimum library ABI version", min_major, min_minor)?,
    }))
}

/// Registers `library` with the core, which checks it in turn. Returns the
/// core's rejection message if it rejects the library.
fn register_with_core(
    cr: &mut OCamlRuntime,
    library: &str,
    versions: &LibraryVersions,
) -> Result<(), String> {
    let register = OCamlClosure::named(CORE_REGISTER_NAME).ok_or_else(|| {
        format!(
            "ocaml-interop: the ocaml-interop-c core registers no {CORE_REGISTER_NAME} function"
        )
    })?;
    let registration: BoxRoot<(String, String, OCamlInt, OCamlInt, OCamlInt, OCamlInt)> = (
        library.to_owned(),
        versions.crate_version.to_owned(),
        i64::from(versions.abi.major),
        i64::from(versions.abi.minor),
        i64::from(versions.min_core_abi.major),
        i64::from(versions.min_core_abi.minor),
    )
        .to_boxroot(cr);
    let result: OCaml<Result<(), String>> = register.call(cr, &*registration);
    result.to_rust()
}

/// Runs the check for `library` and, if it passes, marks this copy as
/// checked.
///
/// # Safety
///
/// The calling thread must hold the OCaml runtime lock.
unsafe fn check(library: &str, versions: &LibraryVersions) -> Result<(), String> {
    let cr = crate::runtime::internal::recover_runtime_handle_mut();
    let core = read_core(cr)?;
    let core_required = cfg!(feature = "without-ocamlopt");
    match judge_core(library, versions, core.as_ref(), core_required) {
        Verdict::Reject(message) => return Err(message),
        Verdict::NoCore => {}
        Verdict::Register => register_with_core(cr, library, versions)?,
    }
    VERSION_CHECKED.store(true, Ordering::Release);
    Ok(())
}

/// Raises OCaml's `Failure message`.
///
/// # Safety
///
/// The calling thread must hold the OCaml runtime lock. The raise skips the
/// destructors of the Rust frames between here and the OCaml handler, so the
/// callers must not own anything that needs dropping.
unsafe fn raise_failure(message: String) -> ! {
    let ocaml_message =
        ocaml_sys::caml_alloc_initialized_string(message.len(), message.as_ptr().cast());
    // Freeing Rust memory does not run the GC, so `ocaml_message` stays valid.
    drop(message);
    ocaml_sys::caml_failwith_value(ocaml_message);
    // caml_failwith_value does not return.
    std::process::abort();
}

/// The body of the entry point that [`version_check!`](crate::version_check)
/// defines: checks this copy of ocaml-interop, advertising `versions` for
/// `library`, against the core. Returns OCaml's `()` if the check passes, and
/// otherwise raises `Failure` with the rejection message. A panic during the
/// check is raised as the exception for Rust panics.
///
/// # Safety
///
/// Must be called from OCaml, as an `external` taking `unit`, so that the
/// calling thread holds the OCaml runtime lock.
#[doc(hidden)]
pub unsafe fn run_version_check(library: &str, versions: &LibraryVersions) -> RawOCaml {
    let outcome = std::panic::catch_unwind(|| check(library, versions));
    match outcome {
        Ok(Ok(())) => UNIT,
        Ok(Err(message)) => raise_failure(message),
        Err(payload) => {
            crate::internal::process_panic_payload_and_raise_ocaml_exception(payload);
            std::process::abort();
        }
    }
}

/// Defines the entry point through which an OCaml library runs the
/// [version check](crate::abi) for its copy of ocaml-interop.
///
/// `ocaml_interop::version_check!(my_library);` defines a C function named
/// `my_library_ocaml_interop_check`, which the library's OCaml code binds and
/// calls first, while its module is initialised:
///
/// ```ocaml
/// external ocaml_interop_check : unit -> unit = "my_library_ocaml_interop_check"
/// let () = ocaml_interop_check ()
/// ```
///
/// `ocaml_interop::version_check!();` names the library after the Rust crate
/// that invokes it (`CARGO_CRATE_NAME`, the package name with `-` replaced by
/// `_`), so a crate named `my-library` defines the same entry point as above.
///
/// The library's name is part of the entry point's name and of the messages.
/// It must be unique among the libraries linked into one program, like every
/// other entry point, and the entry point must stay global when the library's
/// symbols are hidden (list it in the file given to
/// `scripts/hide-symbols.sh`). The library's dune `libraries` must include
/// `ocaml-interop-c`, so that the core is initialised first.
///
/// If the core and this copy are incompatible, the call raises `Failure` with
/// a message naming the library and both sides' versions, and the program
/// stops. With the `without-ocamlopt` feature, the library's exported
/// functions panic until the check has passed. Invoke the macro once per
/// Rust archive.
///
/// ```
/// ocaml_interop::version_check!(my_library);
/// ```
///
/// The entry point's name, `<library>_ocaml_interop_check`, its OCaml type
/// `unit -> unit`, and the messages are frozen: they never change between
/// releases.
#[macro_export]
macro_rules! version_check {
    () => {
        $crate::version_check!(@define env!("CARGO_CRATE_NAME"));
    };
    ($library:ident) => {
        $crate::version_check!(@define stringify!($library));
    };
    // Defines the entry point for the library named by `$library`, a string
    // literal or a macro call that expands to one.
    (@define $library:expr) => {
        const _: () = {
            /// The version check entry point for this library; see
            /// `ocaml_interop::version_check!`.
            #[export_name = concat!($library, "_ocaml_interop_check")]
            pub extern "C" fn ocaml_interop_check(_unit: $crate::RawOCaml) -> $crate::RawOCaml {
                // SAFETY: OCaml calls this as an `external`, holding the
                // runtime lock.
                unsafe {
                    $crate::internal::run_version_check($library, &$crate::internal::THIS_LIBRARY)
                }
            }
        };
    };
}

#[cfg(test)]
mod tests;
