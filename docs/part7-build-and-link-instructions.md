# Part 7: Build and Link Instructions

This section outlines how to prepare and build OCaml and Rust projects using `ocaml-interop`.

## 7.1 OCaml Programs Calling Rust Code

This section details how to structure and build an OCaml executable that calls functions from a Rust library, leveraging Dune to manage the Rust compilation and linking. This approach is based on the patterns observed in project examples like `testing/ocaml-caller` and `docs/examples/*`.

### 7.1.1 Project Structure Overview

A common layout involves an OCaml application and a Rust library, often as a subdirectory within the OCaml project or a related directory in a monorepo structure.

Example:

```text
ocaml_project/
├── dune-project
├── dune
├── my_ocaml_app.ml
└── rust_lib/
    ├── Cargo.toml  <-- Standard Cargo.toml for the Rust library
    ├── dune        <-- Special dune file to build the Rust library
    └── src/
        └── lib.rs
```

### 7.1.2 Rust Library Configuration (`rust_lib/Cargo.toml`)

The Rust library's `Cargo.toml` should specify `staticlib` and/or `cdylib` as crate types. The `name` of the package is crucial as it's used by Dune.

```toml
# ocaml_project/rust_lib/Cargo.toml
[package]
name = "my_rust_lib_crate" # This name will be used in dune files
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["staticlib", "cdylib"]

[dependencies]
ocaml-interop = { path = "../../.." } # Adjust path as needed
```

### 7.1.3 Dune Configuration for Building Rust Code (`rust_lib/dune`)

This Dune file, located within the Rust library's directory, instructs Dune on how to build the Rust static library using Cargo. It defines a rule to produce the static library (`.a` file) and, if needed, a shared library (`.so` or `.dylib`).

Key aspects:
- It directly uses the `Cargo.toml` file located in the `rust_lib` directory.
- It runs `cargo build`.
- It copies the compiled artifacts (`lib<name>.a`, `lib<name>.so`/`lib<name>.dylib`) to the current directory for Dune to find.
- It defines an OCaml library stanza that wraps the foreign Rust archive.

```dune
; ocaml_project/rust_lib/dune

; Rule to build the Rust library using Cargo
(rule
 (targets libmy_rust_lib_crate.a dllmy_rust_lib_crate.so) ; Or .dylib on macOS for the .so
 (deps (source_tree src) Cargo.toml) ; Depends on Rust source and the Cargo.toml file
 (action
  (no-infer
   (progn
    ;; macOS requires these flags because undefined symbols are not allowed by default
    (run sh -c "
        if [ \"$(uname -s)\" = \"Darwin\" ]; then
          export RUSTFLAGS='-C link-args=-Wl,-undefined,dynamic_lookup'
        fi
        cargo build
      ")
    (run sh -c ; Copy shared library, handling .so or .dylib
      "cp target/debug/libmy_rust_lib_crate.so ./dllmy_rust_lib_crate.so 2> /dev/null || \
       cp target/debug/libmy_rust_lib_crate.dylib ./dllmy_rust_lib_crate.so")
    (run cp target/debug/libmy_rust_lib_crate.a ./libmy_rust_lib_crate.a)
   ))))

; OCaml library stanza that makes the Rust static library available to OCaml
(library
 (name my_rust_lib_crate) ; The name OCaml executables will refer to.
                          ; Matches the Rust crate name for consistency.
 (foreign_archives my_rust_lib_crate) ; Base name of the static library (lib<name>.a)
 ; (c_library_flags -lc -lm) ; Include if your Rust code links against standard C/math libraries
                             ; or other system libraries.
)
```
**Note on `Cargo.toml`**: The `(deps ... Cargo.toml)` line in the Dune rule refers to the `Cargo.toml` file located in the same directory as this `rust_lib/dune` file (i.e., `ocaml_project/rust_lib/Cargo.toml`). Ensure this `Cargo.toml` is correctly configured for your Rust library.

### 7.1.4 Main OCaml Executable Configuration (`ocaml_project/dune`)

The Dune file for the main OCaml executable needs to:
- Reference the OCaml library defined in `rust_lib/dune` (e.g., `my_rust_lib_crate`).
- Include `threads`.

```dune
; ocaml_project/dune
(executable
 (name my_ocaml_app)
 (modules my_ocaml_app)
 (libraries
  my_rust_lib_crate ; Refers to the (name ...) in rust_lib/dune
  threads
  (* other ocaml dependencies *)
 )
)
```

### 7.1.5 Build Process

With this setup, Dune handles the entire build process:
1. When `dune build` is invoked for the OCaml executable:
2. Dune sees the dependency on `my_rust_lib_crate`.
3. It processes `ocaml_project/rust_lib/dune`.
4. The `(rule ...)` in `rust_lib/dune` is executed:
   a. `cargo build` compiles the Rust static library.
   b. The `.a` (and `.so`/`.dylib`) files are copied.
5. The `(library ...)` stanza in `rust_lib/dune` makes `libmy_rust_lib_crate.a` available.
6. Dune compiles the OCaml code and links it with `libmy_rust_lib_crate.a` and other specified OCaml libraries.

To build:
```bash
cd path/to/ocaml_project
dune build ./my_ocaml_app.exe
```

To run:
```bash
./_build/default/my_ocaml_app.exe
```
This integrated approach simplifies the build process, as Dune manages the compilation and linking of both OCaml and Rust components.

### 7.1.6 Freeing Boxroot's Memory (Optional)

An OCaml program needs no setup or teardown call for ocaml-interop. A program
that wants the memory holding Rust's roots of OCaml values freed before it
exits, to keep a leak checker quiet, can tear Boxroot down as the last thing
it does, after joining its domains and stopping any Rust threads that entered
OCaml:

```ocaml
(* With ocaml-interop-c (section 7.3): *)
let () = Ocaml_interop_c.teardown ()

(* In a default build, which compiles the same C into the Rust library: *)
external teardown : unit -> unit = "ocaml_interop_c_teardown"
let () = teardown ()
```

Afterwards Rust can no longer create a `BoxRoot`. The rules and the reasons
for them are under "Teardown" in `c/README.md`. Rust no longer exports
`ocaml_interop_setup` and `ocaml_interop_teardown`; a program that bound
them drops the first and binds the C above instead of the second.

## 7.2 Rust Programs Calling OCaml Code

This section explains how to build Rust executables or libraries that call functions written in OCaml. It involves compiling the OCaml code into a static library, using a `build.rs` script in the Rust project to manage the OCaml compilation and linking, and correctly handling the OCaml runtime and FFI declarations.

We'll use the `ocaml-interop-dune-builder` crate to help with the Dune compilation step.

### 7.2.1 Example Project Structure

Consider a Rust project that wants to use an OCaml library:

```text
my_rust_app/
├── Cargo.toml
├── build.rs
├── src/
│   └── main.rs
└── ocaml_math_lib/      <-- OCaml library source code
    ├── dune-project     <-- Defines the Dune project context (can be minimal)
    ├── dune             <-- Dune file for building the OCaml library
    └── math_ops.ml      <-- OCaml implementation
```

### 7.2.2 OCaml Library Preparation (`ocaml_math_lib/`)

The OCaml code needs to be compiled into a static library (`.a` file). Functions intended to be called from Rust should be registered with OCaml's `Callback` mechanism.

#### 7.2.2.1 `ocaml_math_lib/dune-project`
A minimal `dune-project` file:
```dune
(lang dune 3.7)
```

#### 7.2.2.2 `ocaml_math_lib/dune`
This file defines how to build the OCaml object files.
```dune
; ocaml_math_lib/dune

(executables
 (names math_ops) ; Base name for the target
 (modules math_ops)   ; OCaml modules to compile (math_ops.ml)
 (modes object)       ; Compile to object files, not a linked executable
 (libraries threads)  ; `threads` library is required
)
```
This Dune configuration will compile `math_ops.ml` into object files (like `math_ops.cmx`, `math_ops.o`). The `(modes object)` stanza is key here. The output object files will be in `ocaml_math_lib/_build/default/`, since `ocaml_math_lib` is the root of the dune project; the build profile does not change this directory.

To make OCaml functions callable from Rust, you would typically register them in your OCaml code, for example, in `math_ops.ml`:
```ocaml
(* ocaml_math_lib/math_ops.ml *)
let add_ints (a : int) (b : int) : int = a + b

let () =
  Callback.register "add_ints_ocaml" add_ints
```

### 7.2.3 Rust `build.rs` Configuration

The `build.rs` script in your Rust project (`my_rust_app/build.rs`) will use `ocaml-interop-dune-builder` to compile the OCaml library and then instruct Cargo how to link against it.

First, add `ocaml-interop-dune-builder` to your `[build-dependencies]` in `my_rust_app/Cargo.toml`:
```toml
[package]
name = "my_rust_app"
version = "0.1.0"
edition = "2021"

[dependencies]
ocaml-interop = "*" # API currently unstable, use a specific version

[build-dependencies]
ocaml-interop-dune-builder = "*"
cc = "1.0" # For compiling the .o files into a static library
```

Now, the `my_rust_app/build.rs` script:
```rust,ignore
// my_rust_app/build.rs
use ocaml_interop_dune_builder::DuneBuilder;
use std::env;

fn main() {
    let ocaml_lib_source_dir = "ocaml_math_lib";

    // --- Instruct cargo to rerun when OCaml files change ---
    println!("cargo:rerun-if-changed={}/dune", ocaml_lib_source_dir);
    println!("cargo:rerun-if-changed={}/math_ops.ml", ocaml_lib_source_dir);

    // --- Build the OCaml library using DuneBuilder ---
    let builder = DuneBuilder::new(ocaml_lib_source_dir);
        // .with_profile("release") // For release builds
        // .with_dune_invocation(DuneInvocation::System) // If opam exec is not desired

    // The target for Dune to build. For `(executables (names math_ops) (modes object))`,
    // the target is `<name>.exe.o`, one object holding the OCaml runtime, the program and its C stubs.
    // DuneBuilder will then return the path of that object file.
    let dune_target = "math_ops.exe.o";
    // Or, depending on your Dune setup and what you want to build, it could be just `ocaml_lib_name`
    // if that target is defined to produce the necessary objects.

    // This command executes `dune build <dune_target>` within the ocaml_math_lib directory.
    // `build()` returns the object file dune built for the target, and no other .o files.
    let o_files = builder.build(&dune_target);

    if o_files.is_empty() {
        eprintln!("Warning: DuneBuilder found no .o files for target {}.", dune_target);
        eprintln!("Check that the dune target produces .o files in the expected directory:");
        eprintln!("  <dune_project_root>/_build/default/<ocaml_lib_source_dir>/");
        // Potentially panic here if .o files are essential and not found.
    }

    // --- Compile the collected .o files into a static library ---
    // The `cc` crate will compile these OCaml .o files (C stubs are already inside the .exe.o)
    // into a static library (e.g., libocaml_math_compiled_archive.a) and tell Cargo how to link it.
    let mut cc_build = cc::Build::new();
    for o_file in &o_files {
        cc_build.object(o_file);
    }

    // Define the name of the static library that `cc::Build` will create.
    // This is the name Rust will link against.
    let archive_name = "ocaml_math_compiled_archive";
    cc_build.compile(archive_name);

    // `cc::Build::compile` automatically prints the necessary cargo:rustc-link-search
    // and cargo:rustc-link-lib directives for the compiled archive.
    // So, we do NOT need the following manual lines anymore:
    // println!("cargo:rustc-link-search=native={}", ocaml_lib_output_dir.display());
    // println!("cargo:rustc-link-lib=static={}", ocaml_lib_name);

    // Note on OCaml runtime linking:
    // The `ocaml-sys` crate (a dependency of `ocaml-interop`) automatically handles
    // linking the OCaml runtime (libasmrun).
    // You do not need to specify them manually here.
}
```

### 7.2.4 Building and Running

With the above setup:
1.  `cargo build` will:
    a.  Execute `my_rust_app/build.rs`.
    b.  `DuneBuilder` will invoke `dune build` in `ocaml_math_lib/` to compile `math_ops.exe.o`.
    c.  The `build.rs` script will output `cargo:rustc-link-search` and `cargo:rustc-link-lib` to link `libocaml_math_compiled_archive.a`.
    d.  `ocaml-sys` will ensure the OCaml runtime and stdlib are linked.
    e.  Cargo will compile the Rust code and link everything together.
2.  Run the executable: `target/debug/my_rust_app`.

## 7.3 Rust Built Once, and the Version Check

A library can build its Rust once per platform instead of once per OCaml
version, by depending on `ocaml-interop` with `default-features = false` and
the `without-ocamlopt` feature. The Rust archive then contains no C, and the
program gets that C from the `ocaml-interop-c` dune library, compiled for its
OCaml version (see `c/README.md`). Several such libraries can be linked into
one program; each carries its own copy of ocaml-interop, possibly from a
different release, and all of them share the one `ocaml-interop-c`, the core.

Nothing at build or link time checks that a library's copy of ocaml-interop
works with the core it ends up linked with, so each library checks when the
program starts.

### 7.3.1 Running the Check

In the Rust crate, define the library's check entry point once, named after
the library:

```rust
ocaml_interop::version_check!(my_rust_lib_crate);
```

This defines a C function `my_rust_lib_crate_ocaml_interop_check`.
`ocaml_interop::version_check!();`, with no name, names it after the crate
instead (with `-` replaced by `_`). The library's OCaml code binds it and
calls it before anything else, at the top of the module that binds the Rust
functions:

```ocaml
external ocaml_interop_check : unit -> unit = "my_rust_lib_crate_ocaml_interop_check"
let () = ocaml_interop_check ()
```

The dune library lists `ocaml-interop-c` in its `libraries`, which makes the
core initialise before the library's modules:

```dune
(library
 (name my_rust_lib_crate)
 (libraries ocaml-interop-c)
 (foreign_archives my_rust_lib_crate))
```

The name must be unique among the libraries linked into one program, like the
library's other entry points. When the library hides its Rust symbols with
`scripts/hide-symbols.sh`, list the check entry point with the others.

### 7.3.2 What Is Checked

Each side has two versions:

- a release version: ocaml-interop's crate version for the library, and the
  release the core comes from;
- an ABI version, `major.minor`, which changes only when the contract between
  a copy of ocaml-interop and the core changes: a new minor version adds to
  it, a new major version changes or removes part of it.

Each side also states the oldest ABI version of the other side that it works
with ([`abi::MIN_CORE_ABI`](crate::abi::MIN_CORE_ABI) for the library). An
ABI version meets such a requirement when it has the same major version and
at least the required minor version. The library first checks the core's ABI
version against its requirement, then registers with the core, which checks
the library's ABI version against its own. Either side can reject the other,
and the check then raises `Failure`, which stops the program at startup:

```text
Fatal error: exception Failure("ocaml-interop version check failed for library my_rust_lib_crate: the library (ocaml-interop 0.13.0, ABI 2.0) needs core ABI 2.0 or a later 2.x; the core (ocaml-interop-c 0.12.0, ABI 1.0) needs library ABI 1.0 or a later 1.x; rejected by the library")
```

The fix is to build every library and the core from compatible releases: in
this example, upgrade `ocaml-interop-c` to a release with ABI 2.x, or build
the library against an older ocaml-interop.

### 7.3.3 A Library That Never Runs the Check

With the `without-ocamlopt` feature, every function exported with
`#[ocaml_interop::export]` panics if it is called before its library's check
has passed, which raises an exception in OCaml (or aborts the program, for
`noalloc` and `no_panic_catch` functions). A library that forgot the check
fails on its first call, instead of running against a core nobody checked. The
cost is one atomic load per call.

Builds with the default features bundle their own C and normally link no core,
so they enforce nothing. They may still run the check, for example from OCaml
code shared with a `without-ocamlopt` build; it then passes when no core is
linked, and checks the core when one is.

### 7.3.4 Stability

The check's entry point name and type, the values the core registers for it
(`"ocaml_interop.core.abi"`, `"ocaml_interop.core.register"` and
`"ocaml_interop.core.libraries"`, documented in `c/lib/version_check.ml`), and
its messages never change, so that copies of ocaml-interop from any release
can check against cores from any other. `"ocaml_interop.core.libraries"` lists
the libraries the core has accepted, for diagnostics.
