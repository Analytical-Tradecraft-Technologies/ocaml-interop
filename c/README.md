# Per-version C for building Rust once

ocaml-interop's Rust code needs some C that reads OCaml's headers:

- **Boxroot**, which roots OCaml values for `BoxRoot` and for exported
  functions' arguments.
- **`caml_sys_get_domain_state`, which the `ocaml-sys` crate declares**. It
  wraps a macro Rust cannot call. `ocaml-sys` also declares four float
  helpers (`caml_sys_double_val` and friends), but on every supported OCaml
  version their macros are plain 64-bit loads and stores, so ocaml-interop
  does that work in Rust (`src/mlvalues/double.rs`) and this C does not
  define them.
- **`ocaml_interop_runtime_started`**, which ocaml-interop itself declares. It
  reads the runtime's count of running domains, which only OCaml's internal
  headers expose, so `OCamlRuntime::with_domain_lock` can refuse to run before
  the runtime has started. Compiled per version, a future OCaml that changes
  that internal fails to compile this C, instead of every Rust archive
  failing to link or reading the wrong memory.
- **Thread registration** (`ocaml_interop_thread_acquire` and
  `ocaml_interop_thread_release`), which every copy of ocaml-interop in a
  program calls instead of OCaml's `caml_c_thread_register` and
  `caml_c_thread_unregister`, so that the copies share one count per thread
  (see [Thread registration](#thread-registration)).

By default, the build scripts of `ocaml-boxroot-sys`, `ocaml-sys` and
ocaml-interop compile that C with whichever `ocamlopt` they find, so the Rust
build depends on the OCaml version. Built with `default-features = false` and
the `without-ocamlopt` feature, ocaml-interop compiles no C and never runs
`ocamlopt`. The Rust archive then works with every supported OCaml version,
as long as the final link provides this C, compiled for the OCaml version
doing that link.

`c/lib` is a dune library that provides it. It is installed as the opam
package and findlib library `ocaml-interop-c` (`../ocaml-interop-c.opam`), and
this repository's own dune files also call it `ocaml_interop_c`:

| File | Origin |
| --- | --- |
| `boxroot.c`, `boxroot.h`, `ocaml_hooks.c`, `ocaml_hooks.h`, `platform.h` | Boxroot, copied unchanged from the `ocaml-boxroot-sys` 0.4.0 crate (MIT, see `BOXROOT-LICENSE`) |
| `platform.c` | The same, plus `../boxroot-windows.patch`: MinGW has no `posix_memalign`, so Windows uses `_aligned_malloc` and `_aligned_free` |
| `ocaml_sys_helpers.c` | This repository: the `ocaml-sys` helper that ocaml-interop calls, written from its declaration |
| `ocaml_interop_runtime.c` | This repository: `ocaml_interop_runtime_started`. ocaml-interop's build script compiles the same file in a default build |
| `ocaml_interop_threads.c` | This repository: the per-thread registration count and the global setup mutex. ocaml-interop's build script compiles the same file in a default build |
| `ocaml_interop.h` | This repository: declares the functions above that ocaml-interop's Rust code calls |
| `ocaml_interop_c.ml` | This repository: keeps the C objects in the link, and defines the exception raised for Rust panics (see below) |
| `version_check.ml` | This repository: the core's side of the version check with each library's Rust (see below) |

## Using it

1. Build the Rust crate that OCaml calls as a `staticlib`, depending on
   ocaml-interop with `default-features = false` and the `without-ocamlopt`
   feature. No OCaml is needed for this step, so one archive per platform
   serves every OCaml version.
2. Add `ocaml-interop-c` to the `depends` of the OCaml library's opam file.
   It is not in the opam repository, so pin it from this repository first:
   `opam pin add ocaml-interop-c git+https://github.com/Analytical-Tradecraft-Technologies/ocaml-interop.git`.
3. In the dune library that links that archive, add `ocaml-interop-c` to
   `libraries`. The program only links this C, so no header is installed, and
   the Rust archive declares the functions itself.
4. Run the version check from the library's OCaml code when its module is
   initialised: `ocaml_interop::version_check!(my_library);` in the Rust crate
   defines `my_library_ocaml_interop_check`, which the OCaml code binds with
   `external` and calls before anything else. Until it has passed, the
   library's exported functions panic.

When several such libraries are linked into one program, each depends on the
same package, so the program gets one copy of the C, compiled for its OCaml
version.

The library is linked with `-linkall`, and its module calls a C function that
refers to Boxroot, to `ocaml_interop_runtime_started` and to
`ocaml_interop_thread_acquire`. Without that, a
linker that reads static archives once, in order (GNU ld), could leave out the
C, because only the Rust archive, which comes later on the command line, uses
it. `-linkall` is recorded in the installed `.cma` and `.cmxa`, so programs
that use the installed library need no extra flags.

## The panic exception

When a Rust function exported with `#[ocaml_interop::export]` panics,
ocaml-interop raises `Ocaml_interop_c.Rust_panic` with the panic's message.
This library defines that exception and registers it under the name
`"ocaml_interop.rust_panic"`, which ocaml-interop's Rust looks up; programs
do not register anything. Because the program links one copy of this
library, every Rust library in it raises the same exception, and OCaml code
can catch a panic from any of them with
`| exception Ocaml_interop_c.Rust_panic message`. The name and the `string`
payload are fixed, because every Rust archive built against any version of
this library relies on them. A program that registers another exception
under that name replaces this one for every library, so it must not.

When one program links several libraries that each ship such a Rust archive,
each archive must first hide its copies of Rust std and ocaml-interop, and
this library is the C they share. See `docs/multiple-rust-libraries.md`.

## Thread registration

A thread that OCaml did not create must be registered with the runtime before
it enters OCaml, and should be unregistered before it exits. ocaml-interop
registers a thread the first time it enters OCaml through
`OCamlRuntime::with_domain_lock`, and releases it from a thread-local
destructor when the thread exits.

With several copies of ocaml-interop in one program, each copy has its own
thread-local, but OCaml keeps no count: `caml_c_thread_register` returns 0
for a thread that is already registered, and `caml_c_thread_unregister`
detaches a thread whoever registered it. So if each copy registered threads
itself, the first copy to release a thread at exit would detach it while the
others still used it. Rust runs each copy's thread-local destructors as a
batch, in an order that depends on the platform and on which copy the thread
used first, so this cannot be avoided by ordering.

`ocaml_interop_threads.c` is linked once per program, so it counts instead:

- `ocaml_interop_thread_acquire` registers the calling thread on its first
  acquire and remembers whether that call registered it (OCaml returned 1);
  later acquires only count.
- `ocaml_interop_thread_release` counts down, and on the last release
  unregisters the thread if, and only if, the first acquire registered it.
  Threads that OCaml created (the main thread, `Thread.create` threads,
  domains' threads) or that other code registered are never unregistered.
- Releasing more often than acquiring is a programmer error: the process
  aborts with a message instead of corrupting the count. So does finding, at
  the last release, that something else already unregistered the thread.
- If the thread holds its domain lock at its last release, as when it ends
  the process from inside OCaml, it is left registered, since unregistering
  would wait for that lock.

Each thread's count lives in a thread-specific data slot without a
destructor (a pthread key, or a Win32 TLS index on Windows), which stays
readable while Rust's thread-local destructors run at thread exit. C11
`_Thread_local` storage is emulated on MinGW and may already be freed then.

The file also has the core's global setup mutex (a pthread mutex, or a
Win32 slim reader/writer lock on Windows; C11 `<threads.h>` is missing on
macOS). It guards one-time setup, such as creating the slot above, and the
program-wide count of threads the C has registered
(`ocaml_interop_registered_thread_count`). Holding it is quick and never
involves OCaml.

Rules:

- **Never call into OCaml, allocate an OCaml value, or take a domain lock
  while holding the setup mutex.** Threads holding a domain lock take the
  mutex, so waiting for a domain lock while holding it can deadlock.
  Registration and unregistration, which take the domain lock, run outside
  it. Rust does not take the mutex at all.
- **Do not call into OCaml from a thread-local destructor.** The copy's own
  registration guard may already have been dropped, and entering OCaml
  through that copy then panics. Releasing a `BoxRoot` there is fine:
  `boxroot_delete` needs neither the domain lock nor a registered thread.

`caml_c_thread_register` also returns 0, registering nothing, when the
`threads` library has not initialised systhreads, and a thread registered by
nothing crashes when it enters OCaml. So this library depends on
`threads.posix`, whose module forces its own linking and initialises
systhreads before any module that depends on this library runs: every
program that links it can register threads. In a default build, where
ocaml-interop's build script compiles this C instead, the program must link
`threads.posix` itself, as before.

`c/test/test_threads.ml` tests this C on its own, and
`testing/two-libraries` tests two copies of ocaml-interop sharing it.

## The version check

Each library's Rust archive carries its own copy of ocaml-interop, from the
release that library was built with, while the program links one copy of this
library, the core. `version_check.ml` registers the core's versions and a
registration function with `Callback.register`, under names that never
change, and each library's Rust reads them at startup through the entry point
above. Either side rejects the other if their ABI versions are incompatible,
and the program then stops with a message naming the library and both sides'
versions. The module is linked because the library is linked with
`-linkall`, and it is initialised before every library that lists
`ocaml-interop-c` in its `libraries`. See "Rust Built Once, and the Version
Check" in `docs/part7-build-and-link-instructions.md`; the frozen values are
listed at the top of `version_check.ml`.

## Rust declarations

ocaml-interop calls this C through `src/c_ffi/generated.rs`, which bindgen
generates from `boxroot.h` and `ocaml_interop.h`. C is linked by symbol name
only, so a Rust declaration that disagreed with the C, say in a return type,
would link and then corrupt memory. Generated declarations cannot drift from
the headers, and the C files include their headers, so the compiler checks
each definition against its declaration.

After changing a declaration in these headers, or calling another of their
functions from Rust (add it to the allowlist in `c/generate-bindings.sh`),
regenerate the file and commit it:

```sh
cargo install --locked bindgen-cli@0.73.2
make bindings
```

bindgen needs libclang; on macOS, set
`LIBCLANG_PATH="$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib"`
if it does not find Xcode's. The script explains how it keeps the output the
same on every platform and OCaml version. The `C bindings` workflow
(`.github/workflows/c-bindings.yml`) reruns it with the pinned bindgen-cli
and libclang, and fails if the committed file differs.

## Updating Boxroot

The C must match the `ocaml-boxroot-sys` version in `Cargo.lock`: a default
build compiles that crate's copy of it, while the Rust declarations are
generated from this one. `c/check-vendored-boxroot.sh` checks this in CI.
After the crate is upgraded, copy its `vendor/boxroot` files into `c/lib`
again, reapply `c/boxroot-windows.patch`, update the version above, and
regenerate the Rust declarations.
