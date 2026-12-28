## Part 5: Managing the OCaml Runtime (for Rust-driven programs)

If a program originates in Rust and requires interaction with OCaml code, the OCaml runtime must
be explicitly managed by the Rust code.
**Conversely, if OCaml invokes Rust code as a library, the OCaml runtime will have already been
initialized; [`OCamlRuntime::init()`](OCamlRuntime::init) must not be called in such scenarios.**

### 5.1 Runtime Initialization

-   **[`OCamlRuntime::init`]`() -> Result<`[`OCamlRuntimeStartupGuard`]`, String>`:**
    -   Initializes the OCaml C runtime and the `boxroot` system for GC interoperability.
    -   Call it once on the main thread at startup. It returns an error if the host program
        already started the runtime or a previous call to this function initialized it.
-   **[`OCamlRuntimeStartupGuard`]:**
    -   An RAII guard instance returned by [`OCamlRuntime::init()`](OCamlRuntime::init).
    -   Upon being dropped, this guard automatically executes
        `caml_shutdown` and then `boxroot_teardown` to ensure proper cleanup of the OCaml
        runtime. Boxroot goes last because shutting the runtime down still runs its hooks.
    -   It is `!Send` and `!Sync`. To access the runtime, acquire the domain lock as described below.

```rust,no_run
use ocaml_interop::{OCamlRuntime, OCamlRuntimeStartupGuard};

fn main() -> Result<(), String> {
    let _guard: OCamlRuntimeStartupGuard = OCamlRuntime::init()?;
    // The OCaml runtime is now active.
    // ... OCaml operations are performed here ...
    Ok(())
} // _guard is dropped at this point, thereby shutting down the OCaml runtime.
```

### 5.2 Acquiring the Domain Lock

Most OCaml operations mandate that the current thread holds the OCaml domain lock.
-   **[`OCamlRuntime::with_domain_lock`]`(|cr: &mut OCamlRuntime| { /* ... */ })`:**
    -   This is the canonical method for obtaining the [`&mut OCamlRuntime`](OCamlRuntime) handle (`cr`).
    -   It ensures that the current thread is registered as an OCaml domain and acquires the OCaml
        runtime lock. The lock is released upon completion of the closure.
    -   All OCaml interactions should typically be performed within this closure.
    -   It panics if the runtime is not running: before [`OCamlRuntime::init()`](OCamlRuntime::init)
        has returned, or after the [`OCamlRuntimeStartupGuard`] has been dropped.
    -   It also panics if the thread already holds the lock. Use the existing handle for nested calls.

```rust,no_run
# use ocaml_interop::{OCamlRuntime, OCamlRuntimeStartupGuard, ToOCaml, OCaml};
# fn main() -> Result<(), String> {
# let _guard = OCamlRuntime::init()?;
OCamlRuntime::with_domain_lock(|cr| {
    // 'cr' is the &mut OCamlRuntime.
    // All OCaml interactions are performed here.
    let _ocaml_string: OCaml<String> = "Hello, OCaml!".to_ocaml(cr);
    // ... invoke functions from the ocaml! macro, etc. ...
});
# Ok(())
# }
```
