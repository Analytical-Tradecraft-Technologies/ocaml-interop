# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Rust exports accept qualified runtime paths and unnamed arguments. They keep
  documentation and attributes, propagate lint allowances to generated helpers
  and reject `export_name` to keep OCaml declarations in sync with Rust symbols.
- Exported Rust functions can return early, including from loops and match arms.
- OCaml functions and closures with more than three parameters can take
  a mix of Rust values and rooted OCaml arguments. Conversions support
  ten-element tuples in both directions.

- Enhanced validation for functions using `#[ocaml_interop::export]`:
    * **Breaking**. Exported functions must be public (`pub`).
    * **Breaking**. Exported functions cannot be `async`.
    * Functions cannot have generic parameters.
    * Functions cannot be variadic.
- A version check between each library's copy of ocaml-interop and the shared
  `ocaml-interop-c` core, run when the program starts. Each side advertises
  an ABI version (1.0 for now) and the oldest ABI version of the other side it
  accepts, and either side stops the program with a message naming the
  library and both sides' versions when they are incompatible. A library
  defines its entry point with `ocaml_interop::version_check!(my_library)`
  (or `version_check!()`, named after its crate) and calls
  `my_library_ocaml_interop_check` from its OCaml module's
  initialisation; the core registers its side from the new
  `c/lib/version_check.ml`. With the `without-ocamlopt` feature, exported
  functions panic until their library's check has passed, so a library built
  that way must now run the check. Its entry point, the values the core
  registers and its messages are frozen. See section 7.3 of the user guides.
- `ocaml-interop-inspect` crate to inspect runtime OCaml values.
- The `ocaml-interop-c` opam package, which installs the `c/lib` dune library
  under that findlib name. Several OCaml libraries whose Rust is built once
  with `without-ocamlopt` can depend on it, so a program that links them gets
  one copy of the C they need, compiled for its OCaml version. See c/README.md.
- **Derive macros for automatic trait implementation**: New derive macros in the `ocaml-interop-derive` crate:
    * `#[derive(ToOCaml)]` - Automatically generates `ToOCaml` trait implementations for structs and enums.
    * `#[derive(FromOCaml)]` - Automatically generates `FromOCaml` trait implementations for structs and enums.
    * `#[derive(OCamlDescriber)]` describes the OCaml representation of a Rust type.
    * `#[derive(DefaultOCamlMapping)]` lets other types use it in their fields without an explicit `as_` attribute.
    * `#[derive(OCamlType)]` combines all four derives.
- `ocaml-interop-bindgen` generates OCaml types and `external` declarations
  from Rust exports. `Module::render_interface` generates a matching `.mli` file.
  See Part 8 of the guide for a runnable Dune example.
- `#[ocaml_interop::export]` generates bytecode stubs automatically when
  needed. Use `bytecode = "..."` to choose the symbol name.
- A single-field tuple struct can use `#[ocaml(transparent)]` to take the
  representation of its field. Borrowed views can use `as_` to share the
  OCaml type of their owned counterparts.
- **Default type mappings**: `DefaultOCamlMapping` and `DefaultRustMapping` traits for automatic type inference in derive macros.
- `scripts/hide-symbols.sh` also supports Windows (MinGW, x86_64 COFF), with
  MinGW binutils, and the two-library test in `testing/two-libraries` runs
  there too. On COFF the script also clears the COMDAT flag of the sections
  the relocatable link leaves with one, so that the final link cannot share
  them between libraries, and fails if any is left.
- **Flexible function parameters**: OCaml functions can now accept both `OCamlRef` arguments and convertible Rust values.
- `OCamlExecutor`: threads that must not enter the OCaml runtime, such as
  async runtime workers, submit closures that a worker running on an OCaml
  thread executes with the runtime lock held. Each submission returns an
  `OCamlJob`, which can be awaited as a `Future` or waited for with `wait`.
- `scripts/hide-symbols.sh`, which makes every symbol in a Rust staticlib
  local except the entry points it is given, on Linux and macOS, so several
  OCaml libraries can each link their own Rust archive into one program
  without their copies of Rust std and ocaml-interop being merged. A test in
  `testing/two-libraries` links two such libraries, and
  `docs/multiple-rust-libraries.md` describes the design and the changes
  still planned.

### Fixed

- Rust libraries that never call `OCamlRuntime::init` link with the OCaml
  bytecode runtime without enabling `no-caml-startup`. The feature and
  `OCAML_INTEROP_NO_CAML_STARTUP` remain available to disable startup.
- `OCamlRuntime::init` returns an error if the host program has already
  started OCaml. A second startup could crash the process.

- Domain guards and exports own their runtime handles so that a callback
  during a released lock cannot alias the suspended caller's handle.
- Native exports return untagged booleans in a full machine word. Bytecode
  wrappers check the argument count before reading the argument array.
- Passing arbitrary bytes to OCaml strings preserves their contents. Empty
  bigarrays yield empty slices, and misaligned bigarray data is rejected.
- Derives support generic marker types, large sets of constant constructors
  and custom conversions for fields of flat float records. Looking up a
  named OCaml function can be retried after it is registered.
- Dune resolves project paths through symlinks and rebuilds the example and
  test libraries when their Rust or C sources change. The inspector reads
  boxed doubles and identifies tag-zero blocks.

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- `#[ocaml_interop::export]` accepts arguments declared `mut`, such as
  `mut kept: BoxRoot<T>`, and OCaml arguments that spell out their lifetime,
  such as `OCaml<'_, T>`. The first generated code that did not compile, and
  the second was rejected as having no type argument.

- `char` is no longer a bigarray element type. OCaml's `char` bigarrays have
  1-byte elements and a Rust `char` is 4 bytes, so converting a `&[char]` into
  an `Array1<char>` copied four times as many bytes as OCaml had allocated,
  overflowing the heap, and borrowing one read past its end. Each element type
  now also has a compile-time check that its size matches OCaml's. This is a
  breaking change for code that used `Array1<char>`; use `Array1<u8>` instead.

- `ocaml-interop-inspect` reports an infix closure (any function after the
  first in a `let rec ... and ...`) without reading its fields. It treated
  one as an ordinary block and followed its code pointers as values, which
  crashed.

- `OCaml::box_value` (and `alloc_box`) now require the boxed value to be
  `Send + Sync`. The GC drops a `DynBox` on whichever thread runs its
  finalizer, and several domains can borrow the same box at once, so boxing an
  `Rc` or a `Cell` allowed data races from safe code. This is a breaking change
  for code that boxed such values; wrap them in `Arc` and `Mutex` instead.

- `ocaml-interop-inspect` expands each shared block once per inspection and
  reports later references to it as back-references. A value whose blocks
  are shared many times was expanded once per path, which grows
  exponentially, and a cycle was expanded down to the depth limit.

- Joining a Rust worker that finished using OCaml before shutdown but exited
  afterwards no longer blocks waiting to unregister from the stopped runtime.

- `OCamlRuntime::with_domain_lock` called before `OCamlRuntime::init` no
  longer crashes. The thread's failed registration with OCaml was mistaken for
  an earlier one, and entering the runtime then dereferenced null state
  (SIGSEGV). It now panics with a message saying to start the runtime first,
  as it also does after the `OCamlRuntimeStartupGuard` has been dropped, where
  it used to report that the thread already held the runtime lock.

- `Display` for `ocaml_interop_inspect::ValueRepr` no longer panics on long
  string content that is not ASCII. It cut the shown content at byte 50,
  which can fall inside a character.

- `ocaml-interop-inspect` reports an OCaml string's real length and content.
  It reported the block's size in bytes as the length (8 for `""`) and a
  placeholder as the content. Bytes that are not UTF-8 are replaced in the
  content, and the compact view no longer cuts a character in half.
  The inspector rejects padding that would extend past the last word.

- `OCamlRuntimeStartupGuard` no longer implements `Deref`/`DerefMut` to
  `OCamlRuntime`. `OCamlRuntime::init` releases the runtime lock before
  returning the guard, so using the guard as a runtime handle ran OCaml code
  without the lock (allocating through it aborted with "no domain lock held"),
  and let `OCaml` values borrowed from it outlive a garbage collection. Use
  `OCamlRuntime::with_domain_lock` to reach OCaml. This is a breaking change
  for code that dereferenced the guard.

- The derive macros now read every `#[ocaml(...)]` attribute on an item,
  variant or field. Only the first was read, so settings in later ones, such
  as `#[ocaml(polymorphic_variant)]`, were silently ignored, and unknown
  settings in them went unreported.

- Dropping the `OCamlRuntimeStartupGuard` no longer crashes once a garbage
  collection has scanned Boxroot roots on the thread that drops it. Boxroot was
  torn down before the OCaml runtime, and shutting the runtime down then ran
  Boxroot's domain-termination hook on the freed per-domain state (SIGSEGV).
  Boxroot is now torn down after the runtime has shut down.

- `DuneBuilder::new` now finds the dune root the way dune does: the outermost
  directory holding a `dune-workspace` file, or failing that the outermost
  holding a `dune-project` file, checking the OCaml source directory itself
  and not only its parents.

- Dropping a `BoxRoot` after the OCaml runtime has shut down no longer writes
  into freed memory. Shutting down frees every Boxroot pool, including the
  slot of a root that is still alive, so such a root now releases nothing when
  it is dropped.

- `DuneBuilder::build` returns only the object file dune built for the
  requested target. It returned every `.o` file in the target's directory,
  including other executables' objects and foreign stubs already linked into
  the target, which defined symbols twice. A target that does not name a
  file, such as an alias, now panics with a message saying so.

- Releasing the OCaml runtime lock from Rust no longer runs pending OCaml
  signal handlers. This covers `OCamlRuntime::releasing_runtime`, the end of
  `OCamlRuntime::with_domain_lock`, and `OCamlRuntime::init`. An exception
  raised by such a handler jumped over Rust frames without running their
  destructors. The handlers stay pending and run once control is back in
  OCaml.

- Calling an OCaml function by name (`ocaml!`, `OCamlClosure::named`) now
  works for every function of a `let rec ... and ...`, not only the first:
  the others are infix pointers into a shared closure block, which were
  reported as not registered. Looking up a name registered to a value that is
  not a block, such as an integer, now fails cleanly instead of reading a
  header that does not exist.

- With several Rust libraries in one program, each with its own copy of
  ocaml-interop, a thread that entered OCaml through more than one of them
  was unregistered from OCaml by the first copy to clean up when it exited,
  while the other copies' thread-local destructors could still use it. Every
  copy now registers threads through a per-thread count in the shared C
  (`ocaml_interop_thread_acquire` and `ocaml_interop_thread_release` in
  `c/lib`): the first acquire registers the thread, and the last release
  unregisters it, only if that first acquire registered it, so threads that
  OCaml created are never unregistered. Releasing more often than acquiring
  aborts with a message. The C also has a global mutex for one-time setup,
  never held while calling OCaml. The `ocaml_interop_c` library now depends
  on `threads.posix`, so that every program linking it can register threads,
  and a program must use a `c/lib` from this release or later. See
  c/README.md.

- `OCamlRuntime::with_domain_lock` no longer deadlocks when the calling thread
  already holds the runtime lock, as inside an exported function, an
  `OCamlExecutor` job, or another `with_domain_lock`. It now panics with a
  message saying to use the `OCamlRuntime` handle already in scope.

- ocaml-interop declared OCaml's `caml_c_thread_register` and
  `caml_c_thread_unregister` as returning a pointer-sized integer, but they
  return a C `int`. Reading the 32-bit result as 64 bits is undefined
  behaviour: whether a thread counted as registered depended on register bits
  the C side never set. Both now return `c_int`.

- A function exported with `#[ocaml_interop::export]` can no longer keep its
  `OCamlRuntime` handle or its unrooted `OCaml` arguments past the call. The
  generated code gave the handle a `'static` lifetime, so safe code could store
  an argument and read it after a garbage collection had moved or freed it.
  The handle is now borrowed from a value local to the call. This is a
  breaking change for code that stored either; root values with `BoxRoot` to
  keep them.

- A panic caught by `#[export]` no longer leaks. Raising the OCaml exception
  leaves the Rust frame without dropping what it owns, so every panic leaked
  its payload and a C copy of its message (about 2.2 KB per panic with a
  1 KiB message), and a payload's destructor never ran. Both are now dropped
  before the exception is raised. The message is also passed to OCaml whole:
  a message containing a NUL byte used to be replaced with a generic one.

- A function exported with `#[ocaml_interop::export(bytecode = ...)]` that
  takes a `bool` argument now compiles. Its bytecode stub called
  `internal::bool_val`, which did not exist.

- Converting `OCamlBytes` into a Rust `String` no longer builds a `String`
  that is not valid UTF-8, which is undefined behaviour. Invalid sequences are
  now replaced with U+FFFD, as when converting an OCaml `string`. Convert into
  `Vec<u8>` to keep the exact bytes.

- `#[derive(ToOCaml)]` and `#[derive(FromOCaml)]` on a struct whose named
  fields are all `f64` now use OCaml's layout for a record whose fields are
  all floats: a flat block of unboxed doubles. They used a block of boxed
  floats, so OCaml read pointers as numbers, and converting such a record
  from OCaml panicked.

- `#[derive(ToOCaml)]` on a polymorphic variant whose case has a single
  payload now roots the payload while it allocates the variant's block. A
  garbage collection run by that allocation could move the payload, leaving
  the variant pointing at freed memory.

- A bytecode stub generated by `#[ocaml_interop::export(bytecode = ...)]` for a
  function with at most five arguments now takes them as separate parameters,
  which is how the bytecode interpreter passes them. It always expected an
  argument array and count, so it read garbage, and in debug builds aborted on
  its argument count check. The OCaml caller tests now include a bytecode
  program that calls stubs with one, two, five and seven arguments.

- `#[derive(FromOCaml)]` on a polymorphic variant now reads a tuple case with
  several payload values, such as `` `Move of int * int ``, from the tuple
  OCaml stores in the variant's payload field. It read them as consecutive
  fields of the variant block instead, returning garbage or panicking.

- `#[derive(FromOCaml)]` on a polymorphic variant whose cases are named
  `None`, `Some`, `Ok` or `Err` now compiles. The generated code bound each
  case's tag hash to a variable named after the case, which may not shadow
  the prelude's variants.

- `DuneBuilder::with_profile` no longer reads objects from
  `_build/<profile>`. Dune writes to `_build/default` whatever the profile, so
  a non-default profile made the builder panic or read stale objects.

### Changed

- `ocaml-interop-inspect` reports boxed floats and the elements of float arrays
  and flat float records as `ValueRepr::Float`. Matches on `ValueRepr` now
  need a wildcard arm because the enum is non-exhaustive.

- `OCamlDescriber::describe() -> TypeExpr` replaces `ocaml_type_name() -> String`.
  For an existing OCaml type, return `TypeExpr::named("Module.t")`.
- `DefaultOCamlMapping::OCamlType` now requires `'static`. Map a borrowing
  Rust type to an owned marker type with `#[ocaml(as_ = "...")]`.

- Converting an out-of-range `i64` to OCaml `int` panics. Use
  `OCaml::of_i64` to handle the error explicitly.
- Converting an OCaml `int` outside the `i32` range now panics. Convert to
  `i64` to preserve the whole value.
- `ocaml!` supports up to 32 arguments. The `OCamlParam` trait now borrows
  existing roots and takes storage for converted arguments. This replaces
  `RefOrRooted` and changes the interface for custom implementations.

- A panic caught by `#[ocaml_interop::export]` raises the exception
  registered under the name `"ocaml_interop.rust_panic"` instead of
  `"rust_panic_exn"`. The `ocaml-interop-c` package (c/lib) now defines that
  exception as `Ocaml_interop_c.Rust_panic of string` and registers it, so a
  program that links it registers nothing, and every library in it raises
  the same exception. When each program registered its own, the last
  registration won, so a library catching its own exception missed panics
  that another library's Rust raised. This is a breaking change for programs
  that register `"rust_panic_exn"`, which is no longer looked up: one that
  links `ocaml-interop-c` must catch `Ocaml_interop_c.Rust_panic` instead,
  and one that does not must register its exception under the new name, or
  get `Failure`, as before when nothing was registered.

- ocaml-interop reads and writes unboxed floats (boxed `float` payloads,
  `floatarray` elements and all-float record fields) in Rust instead of
  through `ocaml-sys`'s C helpers `caml_sys_double_val`,
  `caml_sys_store_double_val`, `caml_sys_double_field` and
  `caml_sys_store_double_field`. On every supported OCaml version the macros
  those helpers wrap are plain 64-bit loads and stores, so no C is needed,
  and the `ocaml_interop_c` dune library (c/lib) no longer defines them. A
  program that links a `without-ocamlopt` archive and calls those helpers
  itself must now provide them.

- Tearing Boxroot down from an OCaml program moved from ocaml-interop's Rust
  to the shared C. The Rust no longer exports `ocaml_interop_setup` (which did
  nothing) or `ocaml_interop_teardown`: with several libraries, each copy's
  would be hidden by `scripts/hide-symbols.sh`, and the program's one Boxroot
  belongs to the `ocaml-interop-c` core, not to any copy. A program that
  links `ocaml-interop-c` calls `Ocaml_interop_c.teardown ()`; in a default
  build, ocaml-interop's build script compiles the same C
  (`c/lib/ocaml_interop_teardown.c`), and the program binds
  `external teardown : unit -> unit = "ocaml_interop_c_teardown"` instead of
  `"ocaml_interop_teardown"`. A program that bound `ocaml_interop_setup`
  drops that binding, which no longer links. The call stays optional and
  explicit, and is idempotent. It now raises `Invalid_argument` while another
  domain is running or a thread that ocaml-interop registered is still
  registered, rather than freeing memory they may use. It installs a domain
  termination hook that keeps Boxroot from freeing its state a second time
  when the runtime shuts down at exit with `OCAMLRUNPARAM=c` (before, that
  read freed memory and could crash). After it, `BoxRoot::new` panics
  instead of allocating from a freed pool, and dropping a `BoxRoot` still
  does nothing.
  The `#[doc(hidden)]` re-export `ocaml_interop::internal::boxroot_teardown`
  is gone. Programs started from Rust are unchanged: dropping
  `OCamlRuntimeStartupGuard` still shuts the runtime down and then tears
  Boxroot down. See "Teardown" in c/README.md.

### Removed

- **Breaking**. The declarative macros for struct and enum conversion have
  been removed, including `impl_conv_ocaml_record!`, `ocaml_alloc_variant!`
  and `ocaml_unpack_polymorphic_variant!`. Use the derive macros instead.

## [0.12.0] - 2025-05-16

### Added

- Helper for building dune projects for linking into Rust.
- New userguide, replaces old documentation.
- New procedural macro `#[ocaml_interop::export]` in a dedicated `ocaml-interop-derive` crate,
  replaces the older `ocaml_export!` macro.
    * Introduces `OCaml<T>` (non-rooted) and `BoxRoot<T>` (auto-rooted) argument types,
      clarifying rooting strategy and replacing `OCamlRef<T>` for exported function arguments.
    * Direct mapping for Rust primitive types (`f64`, `i64`, `i32`, `bool`, `isize`) as arguments
      and return values, requiring corresponding `[@unboxed]` or `[@untagged]` attributes on the
      OCaml `external` declaration.
    * Automatic panic handling: Rust panics are caught and raised as OCaml exceptions (custom
      `RustPanic` or fallback `Failure`). Disable with `#[ocaml_interop::export(no_panic_catch)]`.
    * Bytecode wrapper generation via `#[ocaml_interop::export(bytecode = "stub_name")]`.
    * `noalloc` attribute: `#[ocaml_interop::export(noalloc)]` for functions that do not
      allocate on the OCaml heap. Requires `&OCamlRuntime` (immutable) and implies no panic catch.
      The OCaml `external` must be annotated with `[@@noalloc]`.

### Changed

- **Argument Handling in Exported Functions**: The `#[ocaml_interop::export]` macro promotes using
  `OCaml<T>` or `BoxRoot<T>` for OCaml value arguments instead of `OCamlRef<T>` to make rooting
  behavior explicit.

### Removed

- Removed the `ocaml_export!` macro.

## [0.11.2] - 2025-05-14

### Fixed

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- Re-acquire the runtime lock before shutting down the OCaml runtime.

## [0.11.1] - 2025-05-07

### Fixed

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- docs.rs documentation build.

## [0.11.0] - 2025-05-07

### Breaking Changes ⚠️

- **Dropped OCaml 4 Support**: This version exclusively supports OCaml 5.x. The underlying `ocaml-sys` dependency is now configured with the `ocaml5` feature, and the library leverages OCaml 5's domain-based concurrency model.
- **Runtime Management Overhaul for OCaml 5**:
    * `OCamlRuntime::init()` now returns `Result<OCamlRuntimeStartupGuard, String>`. The new `OCamlRuntimeStartupGuard` RAII type is responsible for OCaml runtime initialization (including `boxroot_setup`) and shutdown (calling `boxroot_teardown` and `caml_shutdown`).
    * The primary way to obtain an `&mut OCamlRuntime` is now via the new `OCamlRuntime::with_domain_lock(|cr| { ... })` method. This method handles OCaml domain registration and ensures the OCaml lock is held for the duration of the closure.
    * `OCamlRuntime` and `OCamlRuntimeStartupGuard` are now `!Send` and `!Sync` to reflect their thread-affinity with the OCaml runtime and domain state.
    * Removed `OCamlRuntime::init_persistent()` and the unsafe `OCamlRuntime::recover_handle()`.
- **`OCaml::nil()` Signature Change**: The static method `OCaml::nil()` now requires an `&mut OCamlRuntime` argument: `OCaml::nil(cr)`.
- **`BoxRoot<T>` Behavior**:
    * `BoxRoot::new()` and `BoxRoot::keep()` now panic if the underlying `boxroot_create` or `boxroot_modify` calls fail, providing an error message from `boxroot_error_string()`.
    * `BoxRoot<T>` is now explicitly `!Send` and `!Sync`.

### Added

- **OCaml 5 Support**: Full support for OCaml 5, including its domain-based concurrency model. This required significant internal changes to runtime and thread management.
- **`OCamlRuntimeStartupGuard`**: A new public RAII struct returned by `OCamlRuntime::init()`. Its `Drop` implementation handles the OCaml runtime shutdown.
- **`OCamlRuntime::with_domain_lock()`**: New static method to safely acquire a mutable reference to the OCaml runtime within a specific OCaml domain.

### Changed

- **Rust Edition**: Updated the crate's Rust edition from 2018 to 2021.
- **Internal Runtime Handling**: Functions exported to OCaml (via `ocaml_export!`) now use an updated internal mechanism (`crate::internal::recover_runtime_handle_mut()`) compatible with OCaml 5's per-domain runtime state.

### Removed

- **Dropped OCaml 4 Support**.
- `OCamlRuntime::init_persistent()` method.

## [0.10.0] - 2024-01-28

### Added

- Support for OCaml arrays (PR #61 by @mt-caret).
- Support for OCaml float arrays (PR #61 by @mt-caret).

### Changed

- OCaml exceptions are now represented by `OCaml<OCamlException>` values instead of custom `OCamlException` values. This makes them first-class and safer to use because the fact that executing the garbage collector can invalidate references is now encoded in the type (PR #60 by @mt-caret)

## [0.9.2] - 2023-07-27

### Fixed

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- Expansion of bytecode-callable functions (PR #53, reported and debugged by @mt-caret in #52).

## [0.9.1] - 2023-07-12

### Fixed

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- Expansion of bytecode-callable functions.

## [0.9.0] - 2023-07-12

### Added

- Support for OCaml `Bigarray.Array1` values (PR #26 by @g2p)
- Support for callable closure values with more automatic conversion between Rust and OCaml values (PR #44 and PR #45 by @sebastiencs)
- Conversions for `<Box<[u8]>` (PR #47 by @sebastiencs)
- Support for defining bytecode-callable wrappers for functions with `ocaml_export!` macro (PR #50)

## [0.8.8] - 2022-03-23

### Fixed

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- Fixed compilation issue in some environments (PR #43 by @c-cube)

## [0.8.7] - 2021-10-12

### Added

- Conversion for tuples of 10 elements.

### Changed

- Internal changes to tuple conversion handling to use a slightly safer version of `store_field` to construct the tuples.

## [0.8.6] - 2021-10-12

### Fixed

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- Bug in the conversion of `Result<T, E>` (Rust->OCaml) values that could result in memory corruption if the OCaml garbage collector happened to run during the conversion.

## [0.8.5] - 2021-08-16

### Added

- `no-caml-startup` feature flag that disables calls to `caml_startup` when initializing the runtime. This makes `OCamlRuntime::init_persistent()` a noop. It is useful for being able to load code that uses `ocaml-rs` in an utop toplevel (for example, when running `dune utop`). Will be enabled if the environment variable `OCAML_INTEROP_NO_CAML_STARTUP` is set. This is a temporary option that is likely to be removed in the future once a better solution is implemented.

## [0.8.4] - 2021-05-18

### Added

- Implementation of `ToOCaml<T>` for `BoxRoot<T>`.

### Added

- Conversion from/to unit (`()`) values.

## [0.8.3] - 2021-04-30

### Added

- Conversion from/to unit (`()`) values.

## [0.8.2] - 2021-04-27

### Fixed

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- Breakage when building 0.8.1 on arm64 (by @zshipko).

## [0.8.1] - 2021-04-25

### Added

- `custom_ptr_val` method to `OCaml<T>` to obtain pointers to values embedded in OCaml custom blocks (by @g2p). Experimental API.
- `DynBox<T>`, support for custom OCaml values that wrap Rust values (by @g2p). Experimental API.

### Changed

- There is no longer a need to `ocaml_interop_setup` from OCaml programs.

## [0.8.0] - 2021-04-07

### Added

- Support for allocating OCaml polymorphic variants.
- `impl_to_ocaml_polymorphic_variant!` macro.
- `ocaml_alloc_polymorphic_variant!` macro.
- `caml_state` feature flag that gets forwarded to `ocaml-sys`.

## [0.7.2] - 2021-03-18

### Changed

- Bumped `ocaml-sys` dependency to at least `0.20.1`.

## [0.7.1] - 2021-03-18

### Changed

- Bumped `ocaml-boxroot-sys` dependency to `0.2` that includes a `without-ocamlopt` feature flag.

## [0.7.0] - 2021-03-16

### Removed

- `BoxRoot::from_raw` method.
- `BoxRoot::get_raw` method.

## [0.6.0] - 2021-03-15

### Added

- New BoxRoot type for rooted values, implemented by: https://gitlab.com/ocaml-rust/ocaml-boxroot
- `to_boxroot(cr)` method to `ToOCaml` trait.
- Support for OCaml tuples of up to 10 elements (until now tuples containing up to 4 elements were supported)
- `ocaml_interop_setup` and `ocaml_interop_teardown` functions that must be called by OCaml programs before calling Rust code.

### Changed

- Rooted values (both local and global roots) are now handled by BoxRoot.

### Removed

- `ocaml_frame!` macro. BoxRoot replaces the need for opening new local root frames.
- `to_ocaml!` macro. Without local roots this has no advantage for `value.to_ocaml(cr)`.


## [0.5.3] - 2021-01-26

### Security

- Added nul terminator to string passed to `caml_startup` (by @mat13mn)

## [0.5.2] - 2021-01-25

### Added

- `Drop` implementation for `OCamlRuntime` that shuts down the OCaml runtime.

### Changed

- `OCamlRuntime::recover_handle()` now returns a `&mut` reference instead of an owned value.

### Removed

- `OCamlRuntime::shutdown(self)`, now handled by `Drop` implementation.

## [0.5.1] - 2021-01-22

### Added

- Syntax in `impl_from_ocaml_variant!` for variant tags with named fields (records instead of tuples).

## [0.5.0] - 2021-01-20

### Added

- `OCamlRuntime::releasing_runtime(&mut self, f: FnOnce() -> T)` releases the OCaml runtime, calls `f`, and then re-acquires the OCaml runtime. Maybe more complicated patterns should be supported, but for now I haven't given this much thought.
- Support for unpacking OCaml polymorphic variants into Rust values.
- `to_rust(cr: &OCamlRuntime)` method to `OCamlRef<T>` values.
- `OCaml::unit()` method to obtain an OCaml unit value.
- `OCaml::none()` method to obtain an OCaml `None` value.
- Support for tuple-structs in struct/record mapping macros.
- `OCaml::as_ref(&self) -> OCamlRef<T>` method. Useful for immediate OCaml values (ints, unit, None, booleans) to convert them into `OCamlRef`s without the need for rooting.
- `Deref` implementation to get an `OCamlRef<T>` from an `OCaml<T>`.

### Changed

- The GC-handle has been replaced by an OCaml-Runtime-handle that must be passed around as a `&mut` reference. `OCaml<'a, T>` values have their lifetime associated to this handle through an immutable borrow, just like it used to be with the now-gone GC-handle.
- Exported functions don't implicitly open an `ocaml_frame!` anymore, but instead receive an OCaml-runtime-handle as their first argument.
- `ocaml_frame!` doesn't create a GC-handle anymore, but instead takes as input an OCaml-Runtime-handle, and uses it to instantiate a new frame and list of Root-variables through an immutable borrow.
- `ocaml_frame!` is now only required to instantiate Root-variables, any interaction with the OCaml runtime will make use of an OCaml-Runtime-handle, which should be around already. The syntax also changed slightly, requiring a comma after the OCaml-Runtime-handle parameter.
- `OCamlRoot` has been renamed to `OCamlRawRoot`.
- Rust functions that are exported to OCaml must now declare at least one argument.
- Functions that are exported to OCaml now follow a caller-save convention. These functions now receive `OCamlRef<T>`  arguments.
- Functions that are imported from OCaml now follow a caller-save convention. These functions  now receive `OCamlRef<T>`  arguments.
- Calls to OCaml functions don't return `Result` anymore, and instead panic on unexpected exceptions.
- `to_rust()` method is now implemented directly into `OCaml<T>`, the `ToRust` trait is not required anymore.
- `keep_raw()` method in root variables is now `unsafe` and returns an `OCamlRef<T>`.
- `OCaml<T>::as_i64()` -> `to_i64()`.
- `OCaml<T>::as_bool()` -> `to_bool()`.

### Removed

- `ToRust` trait.
- `OCamlRawRooted` type.
- `ocaml_call!` macro.
- `ocaml_alloc!` macro.
- `OCamlAllocToken` type.
- `OCamlRef::set` method (use `OCamlRawRoot::keep` instead).

## [0.4.4] - 2020-11-02

### Fixed

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- Bug in macro when expanding root variables

## [0.4.3] - 2020-11-02

### Added

- Conversion to/from `Result` values.

## [0.4.2] - 2020-10-22

### Fixed

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- Bug in `hd` and `tl` functions of `OCaml<OCamlList<A>>`.

## [0.4.1] - 2020-10-21

### Fixed

- ocaml-interop's Rust code no longer refers to the OCaml runtime internal
  `caml_num_domains_running`, which `OCamlRuntime::with_domain_lock` reads to
  tell whether the runtime has started. A Rust archive built once with
  `without-ocamlopt` would have failed to link, or read the wrong memory,
  with every OCaml version if a later release renamed or changed it. A C
  helper, `ocaml_interop_runtime_started`, now reads it, compiled for the
  OCaml version that links the program: by this crate's build script in a
  default build, against the headers `ocaml-sys` found (the script now has
  `cc` and `ocaml-sys` as build dependencies), and by the `ocaml_interop_c`
  dune library (c/lib) with `without-ocamlopt`. A program that links such an
  archive must use a `c/lib` from this release or later.

- docs.rs documentation build.

## [0.4.0] - 2020-10-20

### Changed

- This crate now depends on [ocaml-sys](https://crates.io/crates/ocaml-sys).
- Switched from `std` to `core` on every place it was possible.

## [0.3.0] - 2020-10-06

### Added

- Support for `Box<T>` conversions (boxed values get converted the same as their contents).
- `OCaml::of_i64_unchecked` as an `unsafe` unchecked version of `OCaml::of_i64`.
- More documentation.
- More tests.

### Changed

- `ocaml_frame!` and `ocaml_export!` macros now expect a list of local root variables. This fixes the hardcoded limit of 8 local roots per frame, and makes each frame allocate only as many roots as are actually needed.
- `to_ocaml!` now accepts an optional third argument. It must be a root variable. In this case an `OCamlRef<T>` is returned instead of an `OCaml<T>`.
- `IntoRust` and `into_rust()` have been renamed to `ToRust` and `to_rust()`.
- `OCaml::of_i64` can fail and return an error now (because of the possibly lost bit).
- Immutable borrows through `as_bytes` and `as_str` for `OCaml<String>` and `OCaml<OCamlBytes>` are no longer marked as `unsafe`.
- Made possible conversions between Rust `str`/`[u8]`/`String`/`Vec<u8>` values and `OCaml<OCamlBytes>` and `OCaml<String>` more explicit (used to be `AsRef<[u8]>` and `AsRef<str>` before).
- Add new `OCamlFloat` type for OCaml boxed floats, to more explicitly differentiate from unboxed float arguments in functions and declarations.

### Removed

- `nokeep` annotation when opening an `ocaml_frame!`/`ocaml_export!` function was removed. Opening the frame without any root variable declaration behaves the same as the old `nokeep` annotation.
- `OCaml<f64>` is no longer a valid representation for OCaml floats, use `OCaml<OCamlFloat>` instead.
- `keep` method in GC handles and `OCaml<T>` values was removed. The `keep` method in root variables should be used instead, or the third optional parameter of the `to_ocaml!` macro.

[Unreleased]: https://github.com/tizoc/ocaml-interop/compare/v0.12.0...HEAD
[0.12.0]: https://github.com/tizoc/ocaml-interop/compare/v0.11.2...v0.12.0
[0.11.2]: https://github.com/tizoc/ocaml-interop/compare/v0.11.1...v0.11.2
[0.11.1]: https://github.com/tizoc/ocaml-interop/compare/v0.11.0...v0.11.1
[0.11.0]: https://github.com/tizoc/ocaml-interop/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/tizoc/ocaml-interop/compare/v0.9.2...v0.10.0
[0.9.2]: https://github.com/tizoc/ocaml-interop/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/tizoc/ocaml-interop/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/tizoc/ocaml-interop/compare/v0.8.8...v0.9.0
[0.8.8]: https://github.com/tizoc/ocaml-interop/compare/v0.8.7...v0.8.8
[0.8.7]: https://github.com/tizoc/ocaml-interop/compare/v0.8.6...v0.8.7
[0.8.6]: https://github.com/tizoc/ocaml-interop/compare/v0.8.5...v0.8.6
[0.8.5]: https://github.com/tizoc/ocaml-interop/compare/v0.8.4...v0.8.5
[0.8.4]: https://github.com/tizoc/ocaml-interop/compare/v0.8.3...v0.8.4
[0.8.3]: https://github.com/tizoc/ocaml-interop/compare/v0.8.2...v0.8.3
[0.8.2]: https://github.com/tizoc/ocaml-interop/compare/v0.8.1...v0.8.2
[0.8.1]: https://github.com/tizoc/ocaml-interop/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/tizoc/ocaml-interop/compare/v0.7.2...v0.8.0
[0.7.2]: https://github.com/tizoc/ocaml-interop/compare/v0.7.1...v0.7.2
[0.7.1]: https://github.com/tizoc/ocaml-interop/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/tizoc/ocaml-interop/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/tizoc/ocaml-interop/compare/v0.5.3...v0.6.0
[0.5.3]: https://github.com/tizoc/ocaml-interop/compare/v0.5.2...v0.5.3
[0.5.2]: https://github.com/tizoc/ocaml-interop/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/tizoc/ocaml-interop/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/tizoc/ocaml-interop/compare/v0.4.4...v0.5.0
[0.4.4]: https://github.com/tizoc/ocaml-interop/compare/v0.4.3...v0.4.4
[0.4.3]: https://github.com/tizoc/ocaml-interop/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/tizoc/ocaml-interop/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/tizoc/ocaml-interop/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/tizoc/ocaml-interop/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/tizoc/ocaml-interop/compare/v0.2.4...v0.3.0
