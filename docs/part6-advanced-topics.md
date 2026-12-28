## Part 6: Advanced Topics

### 6.1 In-depth Examination of Lifetimes and GC Interaction

-   The `'gc` lifetime parameter on [`OCaml<'gc, T>`](OCaml) is of critical importance. It is bound to the
    scope wherein an [`OCamlRuntime`] is active and the domain lock is held
    (e.g., within [`OCamlRuntime::with_domain_lock`](OCamlRuntime::with_domain_lock) or the body of an
    [`#[ocaml_interop::export]`](export)-annotated function).
-   An [`OCaml<'gc, T>`](OCaml) value is guaranteed to be valid only for the duration of that `'gc`
    lifetime. If any invocation into OCaml occurs (which could potentially trigger the GC),
    **or if the OCaml runtime is re-entered through any means (e.g., a callback from OCaml back into
    Rust that then calls OCaml again)**, an unrooted [`OCaml<T>`](OCaml) value may become stale (i.e., a
    dangling pointer). A nested [`OCamlRuntime::with_domain_lock`] call panics instead of re-entering. This is
    because such re-entrancy can lead to GC cycles or other runtime operations that invalidate
    previous, unrooted handles.
-   **It is imperative to root OCaml values using [`BoxRoot<T>`](BoxRoot) if they need to be preserved
    across OCaml calls, runtime re-entrancy, or Rust scopes where the original `'gc` lifetime
    does not apply.**

### 6.2 [`OCamlRef<'a, T>`](OCamlRef) Detailed Explanation

-   [`OCamlRef<'a, T>`](OCamlRef) constitutes a lightweight reference to an OCaml value. The lifetime `'a` is
    typically the lifetime of a borrowed [`OCaml<T>`](OCaml) or [`BoxRoot<T>`](BoxRoot).
-   Its primary application is for passing arguments to OCaml functions declared with the [`ocaml!`]
    macro.
-   It does not, in itself, provide rooting; the value to which it refers must already be valid
    and appropriately rooted for the duration of the call.
-   [`OCamlRef<T>`](OCamlRef) instances possess a `.to_rust(cr)` method for conversion,
    which requires an explicit [`OCamlRuntime`] reference.

### 6.3 Interacting with OCaml Closures

[Content to be added later. This section will explain how to work with OCaml closures.]

### 6.4 Tuples

OCaml tuples can be seamlessly converted to and from Rust tuples. The `ocaml-interop` crate
provides implementations of [`ToOCaml<T>`](ToOCaml) and [`FromOCaml<T>`](FromOCaml) for tuples up to a certain arity
(currently 10 elements), mapping OCaml's `*` types to Rust's `()` tuple types.

**Key Concepts:**

*   **Representation:** An OCaml tuple like `int * string` is represented in Rust as
    `OCaml<(OCamlInt, String)>` when received as an argument or an unrooted value.
*   **Conversion from OCaml to Rust:**
    *   You can convert an entire `OCaml<(OCamlTypeA, OCamlTypeB, ...)>` to a Rust tuple
        `(RustTypeA, RustTypeB, ...)` using the `.to_rust()` method. This is generally the most
        direct way.
    *   Individual elements of an `OCaml<(OCamlTypeA, OCamlTypeB)>` can be accessed as
        `OCaml<OCamlTypeA>` and `OCaml<OCamlTypeB>` using `.fst()` and `.snd()` methods
        respectively (with `.tuple_3()`, `.tuple_4()`, etc., for larger tuples if those
        accessors are defined on the `OCaml<T>` type for tuples). These individual [`OCaml<T>`](OCaml)
        elements can then be converted to their Rust counterparts using `.to_rust()`.
*   **Conversion from Rust to OCaml:**
    *   A Rust tuple `(RustTypeA, RustTypeB, ...)` can be converted to an
        `OCaml<(OCamlTypeA, OCamlTypeB, ...)>` using `.to_ocaml(cr)` or, more commonly for
        return values, to a `BoxRoot<(OCamlTypeA, OCamlTypeB, ...)>` using `.to_boxroot(cr)`.

**Example:**

For a complete buildable example demonstrating OCaml-Rust tuple interoperability, please see the `docs/examples/tuples/` directory.

### 6.5 Records

OCaml records can be seamlessly converted to and from Rust structs using the
`#[derive(ToOCaml, FromOCaml)]` macros provided by `ocaml-interop`. These derive macros automatically
generate the necessary trait implementations for your Rust struct, handling the
field-by-field mapping.

**Key Concepts:**

*   **Rust Struct Definition:** Define a plain Rust struct that mirrors the OCaml record's
    structure.
*   **Derive Macros:** Use `#[derive(ToOCaml, FromOCaml)]` on your Rust struct to enable
    bidirectional conversion. You can also derive just one trait if only one-way conversion is needed.
    *   The derive macros automatically generate implementations based on the struct's fields.
    *   For custom type mappings, use the `#[ocaml(as_ = "OCamlType")]` attribute on individual fields
        (e.g., `#[ocaml(as_ = "OCamlInt")] count: i64` to map a Rust `i64` field to OCaml's `int` type).
    *   **Crucially, the order of fields in your Rust struct must exactly match the order
        of fields in the OCaml record definition.**
    *   Use `#[ocaml(as_ = "OCamlMarkerType")]` on the struct itself if the OCaml type name differs
        from the Rust struct name. For example, if your Rust struct is `MyPersonStruct` and the 
        OCaml record type should be represented as `OCamlPersonRecord`, use
        `#[derive(ToOCaml, FromOCaml)] #[ocaml(as_ = "OCamlPersonRecord")] struct MyPersonStruct { ... }`.
        If the Rust type is generic, the marker type gets the same parameters, unless they are written
        (e.g., `#[ocaml(as_ = "OCamlPair<T>")]`).
    *   Derive [`DefaultOCamlMapping`](derive@DefaultOCamlMapping) to use this struct in
        another type without specifying `as_` on each field.
*   **Newtypes** use a single-constructor variant by default. Add `#[ocaml(transparent)]`
    to a one-field tuple struct to give it the same representation as the field. For
    example, `struct Meters(f64)` then maps to `type meters = float`. Derive
    `DefaultOCamlMapping` so the macros can identify this alias. If you use `as_`
    instead, make sure the target has the same representation.
*   **Records of floats** use a flat block of doubles when every field in the OCaml record
    declaration has type `float`. The macros recognize [`OCamlFloat`] and transparent
    wrappers around it. For an alias defined in OCaml, use `#[ocaml(as_ = "OCamlFloat")]`
    on the field. A field declared with a type variable such as `'a` remains boxed even
    if a particular instance uses `float`.
*   **Binding generation** uses the same layout rules to generate the OCaml type
    definition. `#[derive(OCamlType)]` combines both conversions with
    [`DefaultOCamlMapping`](derive@DefaultOCamlMapping) and [`OCamlDescriber`](derive@OCamlDescriber).
    See [Part 8](crate::user_guides::part8_binding_generation).
*   **Conversion Methods:**
    *   **From OCaml to Rust:** Once the [`FromOCaml<T>`](FromOCaml) trait is implemented via the derive macro,
        an `OCaml<YourRecordMarker>` (where `YourRecordMarker` is the Rust marker type for the OCaml
        record) can be converted to an instance of your Rust struct using the `.to_rust()` method.
    *   **From Rust to OCaml:** Similarly, with the [`ToOCaml<T>`](ToOCaml) trait implemented via the derive macro,
        an instance of your Rust struct can be converted to `OCaml<YourRecordMarker>` using `.to_ocaml(cr)` or,
        more commonly for return values from exported functions, to `BoxRoot<YourRecordMarker>` using
        `.to_boxroot(cr)`.

**Example:**

For a complete buildable example demonstrating OCaml-Rust record interoperability, please see the `docs/examples/records/` directory.

### 6.6 Variants and Enums

OCaml variants, akin to Rust enums, define a type that can be one of
several distinct forms (constructors), each optionally carrying data.
The `ocaml-interop` crate provides derive macros to simplify conversions
between Rust enums and OCaml variants.

**Key Concepts:**

*   **Rust Enum Definition:** Define a Rust enum where each variant mirrors an
    OCaml constructor.
    *   OCaml constructors without arguments (e.g., `| Nothing`) map to Rust
        enum variants without fields (e.g., `Nothing`).
    *   Map a constructor with one argument such as `| IntVal of int` to
        `IntVal(#[ocaml(as_ = "OCamlInt")] i64)`. By default, `i64` maps to `int64`.
    *   Map `| PairVal of string * int` to a multi-field tuple variant such as
        `PairVal(String, #[ocaml(as_ = "OCamlInt")] i64)`.
    *   Inline records such as `| Rect of { w : float; h : float }` map to struct
        variants such as `Rect { w: f64, h: f64 }`. Their float fields are boxed.

*   **Order is Crucial:** The most critical aspect when mapping OCaml variants
    is that **the order of variants in your Rust enum definition
    must exactly match the order of constructors in the OCaml variant type
    definition.** OCaml assigns tags to variant constructors based on this
    order (separately for constructors with and without arguments), and the
    derive macros rely on this positional correspondence.

*   **Derive Macros:** Use `#[derive(ToOCaml, FromOCaml)]` on your Rust enum to enable
    bidirectional conversion. These derive macros generate [`ToOCaml`] (Rust to OCaml)
    and [`FromOCaml`] (OCaml to Rust) trait implementations automatically.
    *   If only one-way conversion is needed, you can derive just `ToOCaml` or `FromOCaml`.

*   **Derive Macro Usage:**
    The derive macros work directly on your Rust enum definition. Use attributes
    for custom type mappings when needed.

    ```rust
    # use ocaml_interop::*;
    // OCaml definition:
    // type status =
    //   | Ok                (* First constructor, no arguments *)
    //   | Error of string   (* Second constructor, one argument *)
    //   | Retrying of int   (* Third constructor, one argument *)

    #[derive(Debug, PartialEq, ToOCaml, FromOCaml)]
    #[ocaml(as_ = "OCamlStatus")]
    pub enum Status {
        Ok,
        Error(String),
        Retrying(#[ocaml(as_ = "OCamlInt")] i64),
    }

    // Rust marker type for the OCaml `status`
    pub enum OCamlStatus {}
    ```

    *   **Field Attribute Details:**
        *   For enum variants with data, use `#[ocaml(as_ = "OCamlType")]` attributes on fields
            to specify the OCaml representation (e.g., `#[ocaml(as_ = "OCamlInt")]` for an OCaml
            `int` that corresponds to a Rust `i64` field).
        *   For variants without payloads, no attributes are needed.
    *   **Enum Attribute:** Use `#[ocaml(as_ = "OCamlMarkerTypeName")]` on the enum itself if the Rust
        enum and the OCaml marker type (used as `OCaml<OCamlMarkerTypeName>`) have different names.

*   **Conversion Methods:**
    *   **From OCaml to Rust:** An `OCaml<YourVariantMarker>` is converted to
        your Rust enum using `.to_rust()`.
    *   **From Rust to OCaml:** An instance of your Rust enum is converted to
        `OCaml<YourVariantMarker>` using `.to_ocaml(cr)` or to
        `BoxRoot<YourVariantMarker>` using `.to_boxroot(cr)`.

*   **OCaml Variant Tags:**
    *   OCaml constructors without arguments are represented as
        immediate integers. Their tag is effectively their index among
        other argument-less constructors (0, 1, 2...).
    *   OCaml constructors with arguments are represented as "blocks" (a
        pointer to a memory region). Their tag is their index among other
        argument-bearing constructors (0, 1, 2...).
    *   The `ocaml-interop` derive macros correctly derive and use these tags based
        on the ordering of variants in your Rust enum definition.

**Example:**

For a complete buildable example demonstrating OCaml-Rust variant/enum interoperability, please see the `docs/examples/variants/` directory.

### 6.7 Polymorphic Variants

Interaction with OCaml polymorphic variants is supported via derive macros
that leverage name-based matching. Polymorphic variants are particularly useful
for flexible data modeling and interoperability scenarios.

**Key Concepts:**

1.  **Name-Based Matching:**
    *   Unlike regular variants, polymorphic variants are matched by their
        **name** (e.g., Rust `MyVariant` for OCaml `` `MyVariant ``). Names must
        match exactly, including casing (e.g., `Set_speed` in Rust for
        `` `Set_speed `` in OCaml).
    *   The order of constructors in OCaml or Rust definitions is not
        significant for the mapping, only the names.

2.  **Rust Enum Equivalence:**
    *   A corresponding Rust enum is typically defined to represent the
        OCaml polymorphic variant.

3.  **Derive Macros:**
    *   Use `#[derive(ToOCaml, FromOCaml)]` on your Rust enum to enable conversion
        to and from OCaml polymorphic variants.
    *   The derive macros automatically handle the name-based matching and generate
        the appropriate conversion code.

**Polymorphic Variant Attributes:**

*   **Enum-Level Attributes:**
    *   **`#[ocaml(polymorphic_variant)]`** - **Required**. Marks the enum as representing
        a polymorphic variant type. This distinguishes it from regular OCaml variants.
    *   **`#[ocaml(as_ = "OCamlMarkerType")]`** - Optional. Specifies a custom OCaml marker
        type name if different from the Rust enum name.

*   **Variant-Level Attributes:**
    *   **`#[ocaml(tag = "custom_tag_name")]`** - Optional. Overrides the default tag name
        for a specific variant. Use this when the OCaml polymorphic variant tag differs
        from the Rust variant name.
        ```rust,ignore
        #[derive(ToOCaml, FromOCaml)]
        #[ocaml(polymorphic_variant)]
        enum Action {
            Start,                                    // Maps to `Start
            #[ocaml(tag = "set_speed")]
            SetSpeed(i64),                           // Maps to `set_speed instead of `SetSpeed
        }
        ```

*   **Field-Level Attributes:**
    *   **`#[ocaml(as_ = "OCamlType")]`** - Optional. Specifies the OCaml type for individual
        fields when the default mapping is not suitable.
        ```rust,ignore
        #[ocaml(tag = "set_speed")]
        SetSpeed(#[ocaml(as_ = "OCamlInt")] i64),   // Field mapped to OCamlInt
        ```

**Example:**

For a complete buildable example demonstrating OCaml-Rust polymorphic variant interoperability, please see the `docs/examples/polymorphic_variants/` directory.

### 6.8 Bigarrays

Use `as_slice()` to borrow a one-dimensional bigarray without copying. An empty bigarray
yields an empty slice. Misaligned data, such as a file mapping at an unaligned offset,
causes a panic. Converting a Rust slice or vector to a bigarray copies the elements.

```rust,no_run
use ocaml_interop::{bigarray::Array1, OCaml, OCamlRuntime, ToOCaml};

#[ocaml_interop::export]
pub fn scale_floats(cr: &mut OCamlRuntime, arr: OCaml<Array1<f64>>, factor: f64) -> OCaml<Array1<f64>> {
    let scaled: Vec<f64> = arr.as_slice().iter().map(|x| x * factor).collect();
    scaled.to_ocaml(cr)
}
```

While Rust borrows the slice, prevent writes from other domains or native code, including
through overlapping subarrays or a mapped file. Use the same lock as writers or give
Rust exclusive access for the duration of the borrow. The same rule applies when borrowing
an OCaml `bytes` value with `as_bytes()`. Even copying requires stable data during the read.

### 6.9 Threading Considerations

OCaml 5 runs OCaml code on domains, and each domain has a runtime lock. A thread must hold its
domain's lock to read OCaml values or call OCaml code. In `ocaml-interop`, a
[`&mut OCamlRuntime`](OCamlRuntime) is the proof that the current thread holds it.

#### Rust functions called from OCaml

A function exported with [`#[ocaml_interop::export]`](export) runs on the OCaml thread that called
it, which already holds the lock. Rust work that takes a while and does not touch OCaml values
should release the lock with [`OCamlRuntime::releasing_runtime`], so the domain's other OCaml
threads can run. Copy what the work needs out of OCaml values first; the borrow checker rejects
`OCaml<T>` values inside the closure.

```rust,no_run
# use ocaml_interop::*;
#[ocaml_interop::export]
pub fn byte_sum(cr: &mut OCamlRuntime, data: OCaml<OCamlBytes>) -> OCaml<OCamlInt> {
    let data: Vec<u8> = data.to_rust();
    let sum: i64 = cr.releasing_runtime(|| data.iter().map(|byte| i64::from(*byte)).sum());
    sum.to_ocaml(cr)
}
```

Pending OCaml signal handlers are not run when the lock is released, because an exception raised
by one would jump over Rust frames without running their destructors. They run once control is
back in OCaml.

#### Threads that Rust creates

[`OCamlRuntime::with_domain_lock`] registers the calling thread with the OCaml runtime and waits for
the lock (see [Part 5](user_guides::part5_managing_the_ocaml_runtime_for_rust_driven_programs)).
That suits a few long-lived threads. It is a poor fit for an async runtime's worker threads or a
pool of short-lived threads: waiting for the lock blocks every task scheduled on that worker, and
each new thread has to register.

#### Running OCaml code for other threads: [`OCamlExecutor`]

[`OCamlExecutor`] lets any thread get OCaml code run without entering the runtime itself:

1. [`OCamlExecutor::create`] returns a cloneable submitting handle and an [`OCamlExecutorWorker`].
2. A thread that OCaml owns, for example one started with `Thread.create`, calls an exported
   function that runs [`OCamlExecutorWorker::run`]. The worker waits for jobs with the lock
   released and runs each job with the lock held, one at a time, in submission order.
3. Other threads call [`OCamlExecutor::submit`] with a closure. It never blocks and returns an
   [`OCamlJob`], which async code can `.await` and other threads can [`wait`](OCamlJob::wait) on.
4. [`OCamlExecutorWorker::run`] returns once every [`OCamlExecutor`] handle has been dropped.

```rust,no_run
# use ocaml_interop::*;
# use std::sync::Mutex;
ocaml! {
    fn make_greeting(name: String) -> String;
}

static EXECUTOR: Mutex<Option<OCamlExecutor>> = Mutex::new(None);
static WORKER: Mutex<Option<OCamlExecutorWorker>> = Mutex::new(None);

/// OCaml calls this once, before starting the worker thread.
#[ocaml_interop::export]
pub fn executor_create(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    let (executor, worker) = OCamlExecutor::create();
    *EXECUTOR.lock().unwrap() = Some(executor);
    *WORKER.lock().unwrap() = Some(worker);
}

/// OCaml runs this on its own thread: `Thread.create executor_run ()`.
#[ocaml_interop::export]
pub fn executor_run(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    let worker = WORKER.lock().unwrap().take().expect("executor_create was not called");
    worker.run(cr);
}

/// Any thread or async task, holding a clone of the executor.
async fn greet(executor: OCamlExecutor, name: String) -> Result<String, OCamlJobError> {
    executor
        .submit(move |cr| make_greeting(cr, &name).to_rust::<String>(cr))
        .await
}
```

Things to keep in mind:

- Only `Send` Rust values cross between threads. A job converts its inputs to OCaml and its result
  back to Rust before it returns; OCaml values never leave the worker thread.
- A job that panics, including one whose OCaml call raises an exception, reports
  [`OCamlJobError::Panicked`]. A job that never ran because the worker stopped reports
  [`OCamlJobError::Closed`]. Dropping an [`OCamlJob`] does not cancel the job.
- Do not call [`OCamlJob::wait`] while holding the runtime lock, and do not make a job wait for
  another job on the same executor. The worker needs the lock, and it runs one job at a time, so
  either wait would never end. In an exported function, wait inside
  [`OCamlRuntime::releasing_runtime`].

For a complete buildable example, see the `docs/examples/executor/` directory. It shows a shorter-lived
variant: the OCaml thread that calls into Rust runs the worker itself until the Rust thread has finished
submitting jobs.

### 6.10 The `noalloc` Attribute In-Depth (Placeholder)

[Content to be added later. This section will cover advanced details, restrictions, and best practices for the `noalloc` attribute.]
