## Part 8: Binding Generation

`ocaml-interop-bindgen` generates OCaml type definitions and `external` declarations from
Rust. The generator reads the same field attributes as the conversion macros. Rebuilding
the module after a Rust change keeps the signatures, field order and constructor tags in sync.

### 8.1 Overview

1.  Derive `OCamlType` on the Rust types to expose.
2.  Export the functions with `#[ocaml_interop::export]`, as usual.
3.  Write a small program that chooses what to declare, and in which modules.
4.  Run it in the build, and use its output as an OCaml module.

### 8.2 Describe the Types

```rust
use ocaml_interop::{OCaml, OCamlInt, OCamlRuntime, OCamlType, ToOCaml};

#[derive(OCamlType)]
pub struct Person {
    name: String,
    #[ocaml(as_ = "OCamlInt")]
    age: i64,
}

#[derive(OCamlType)]
pub struct Team {
    name: String,
    members: Vec<Person>,
}

#[ocaml_interop::export]
pub fn add_member(cr: &mut OCamlRuntime, team: OCaml<Team>, person: OCaml<Person>) -> OCaml<Team> {
    let mut team: Team = team.to_rust();
    team.members.push(person.to_rust());
    team.to_ocaml(cr)
}
```

`#[derive(OCamlType)]` expands to `#[derive(ToOCaml, FromOCaml, DefaultOCamlMapping, OCamlDescriber)]`.
For one-way conversions, derive the traits you need individually. Include `OCamlDescriber`
on types that appear in generated signatures.

The `DefaultOCamlMapping` derive on `Person` lets the macros infer the type of
`members` without an explicit `#[ocaml(as_ = "OCamlList<Person>")]`. On `age`,
`#[ocaml(as_ = "OCamlInt")]` changes the default mapping of `i64` from `int64` to `int`.

Exported functions that you bind by hand can continue to use types without descriptions.

### 8.3 Choose What to Declare

Add a binary to the same package as the library. This one writes the OCaml code to stdout.

```rust,ignore
// src/bin/generate_team_bindings.rs
use my_rust_lib::{Person, Team};
use ocaml_interop_bindgen::{signature, Error, Module};

fn main() -> Result<(), Error> {
    let mut root = Module::new();

    root.module("Types", |types| {
        types.ty::<Person>().ty::<Team>();
    });
    root.external(signature!(my_rust_lib::add_member));

    print!("{}", root.render()?);
    Ok(())
}
```

The generated module defines both records before the function that uses them.

```ocaml
module Types = struct
  type person = {
    name : string;
    age : int;
  }
  type team = {
    name : string;
    members : person list;
  }
end
external add_member : Types.team -> Types.person -> Types.team = "add_member"
```

-   `render()` orders declarations by dependency. Types used by an exported function default
    to the outermost module. Use `ty` to place them elsewhere.
-   For a generic type, pass any valid type arguments to `ty`, as in
    `types.ty::<Entry<String, String>>()`. Rust needs concrete arguments to type-check the
    generator. The OCaml declaration remains generic. See
    [`OCamlVar`](crate::describe::OCamlVar) for parameters with custom trait bounds.
-   Types in different modules can share a name. The generator distinguishes them by Rust type.
-   `external_as("add", signature!(my_rust_lib::add_member))` gives the OCaml function a shorter name.
-   Pass the full path to `signature!`. The macro needs a helper that `#[ocaml_interop::export]`
    defines next to the function. Importing or re-exporting only the function omits that helper.
    For a private module, define a `pub fn define_bindings(module: &mut Module)` inside it and
    call that from the generator.

### 8.4 How the Types Are Declared

| Rust                                                        | OCaml                                          |
|-------------------------------------------------------------|------------------------------------------------|
| `struct Point { x: f64, y: f64 }`                           | `type point = { x : float; y : float; }`       |
| `struct Pair(i64, bool)`                                    | `type pair = (int64 * bool)`                   |
| `struct Name(String)`                                       | <code>type name = \| Name of string</code>     |
| `#[ocaml(transparent)] struct Name(String)`                 | `type name = string`                           |
| `struct Token;`                                             | `type token` (abstract)                        |
| `enum Shape { Empty, Circle(f64), Rect { w: f64, h: f64 } }`| <code>type shape = \| Empty \| Circle of float \| Rect of { w : float; h : float }</code> |
| `#[ocaml(polymorphic_variant)] enum Color { Red, Gray(f64) }`| <code>type color = [ \| \`Red \| \`Gray of float ]</code> |
| `struct Entry<K, V> { key: K, value: V }`                   | `type ('a, 'b) entry = { key : 'a; value : 'b; }` |

The generator adds `[@@boxed]` to single-field records and single-constructor variants
with one payload so that compiler settings cannot change their representation.

-   `#[ocaml(name = "...")]` renames a type, field or variant. By default the generator uses
    `snake_case` for types and keeps the Rust names of fields and constructors. For a
    single-field tuple struct, `name` changes the type name only. Place such structs with
    identical constructor names in separate modules.
-   `#[ocaml(tag = "...")]` selects the tag of a polymorphic variant. It also changes the
    tag used by the conversions.
-   `#[ocaml(transparent)]` turns a single-field tuple struct into an alias. Derive
    `DefaultOCamlMapping` on the wrapper so records containing it use the right layout.

Include the bounds required by the conversion traits on generic types.

```rust
# use ocaml_interop::{DefaultOCamlMapping, FromOCaml, OCamlDescriber, ToOCaml};
#[derive(FromOCaml, ToOCaml, DefaultOCamlMapping, OCamlDescriber)]
struct Entry<T>
where
    T: DefaultOCamlMapping + ToOCaml<T::OCamlType> + FromOCaml<T::OCamlType>,
{
    key: String,
    value: T,
}
```

Recursive types such as `struct Tree<T> { value: T, children: Vec<Tree<T>> }` also need
`T: 'static`. Each generic type has one OCaml declaration for all its instances. If a field
uses an associated type such as `T::Name`, specify its OCaml representation with `as_` or
give the field its own type parameter.

A [`DynBox<T>`](crate::DynBox) becomes an abstract OCaml type. The concrete Rust type
`T` needs no description, but cannot be a generic parameter because each instantiation
would need a separate abstract type. Choose a name for the box with `ty_as`.

```rust,ignore
#[ocaml_interop::export]
pub fn create_counter(cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<DynBox<Mutex<u64>>> {
    OCaml::box_value(cr, Mutex::new(0))
}

// In the generator. Without this, it is `type mutex`
root.ty_as::<DynBox<Mutex<u64>>>("counter");
```

Use `as_` to map a borrowed view to the OCaml type of the owned data.
Only the owned type needs a description.

```rust
# use ocaml_interop::{FromOCaml, OCamlDescriber, ToOCaml};
#[derive(FromOCaml, ToOCaml, OCamlDescriber)]
struct Message {
    text: String,
}

#[derive(ToOCaml)]
#[ocaml(as_ = "Message")]
struct MessageRef<'a> {
    #[ocaml(as_ = "String")]
    text: &'a str,
}
```

For a generic owned type, preserve the type parameters in the view. For example, define
`PairRef<'a, T>` for `Pair<T>`. Specializing the view to `Pair<f64>` risks changing the
[layout of a float record](crate::user_guides::part6_advanced_topics). When the target
derives the conversions, the macros can check this at compile time. For types defined
outside Rust you must verify the layout yourself.

### 8.5 Types That Are Already Defined in OCaml

Implement [`OCamlDescriber`](trait@crate::OCamlDescriber) with the path to the existing type.
If updating a manual implementation, replace `ocaml_type_name() -> String` with
`describe() -> TypeExpr`.

```rust
use ocaml_interop::{describe::TypeExpr, OCamlDescriber};

/// `Calendar.Date.t`
struct OCamlDate;

impl OCamlDescriber for OCamlDate {
    fn describe() -> TypeExpr {
        TypeExpr::named("Calendar.Date.t")
    }
}
```

Use [`TypeExpr::named`](crate::describe::TypeExpr::named) for names and the other
[`TypeExpr`](crate::describe::TypeExpr) variants for expressions such as tuples.
The generator cannot inspect OCaml aliases. For an alias such as `type t = float`,
use `#[ocaml(as_ = "OCamlFloat")]` on fields of that type so that
[float records](crate::user_guides::part6_advanced_topics) have the correct layout.

### 8.6 Limitations

`render()` reports an error for unsupported declarations, including the following cases.

-   Invalid identifiers, OCaml keywords and names that hide a required type.
-   Recursive tuple structs or aliases. Use a record or variant for recursion.
-   Polymorphic variants that refer to themselves with different type arguments.
-   Records where the derive macros and generated OCaml disagree about whether every field
    is a float. For example, a bound such as `T: DefaultOCamlMapping<OCamlType = OCamlFloat>`
    constrains Rust without telling OCaml that `'a` is a float. Map each such field explicitly
    with `#[ocaml(as_ = "OCamlFloat")]`.
-   Mutually recursive types split across modules.
-   Functions that return a function directly. Wrap the result in a `#[ocaml(transparent)]`
    type to keep OCaml from counting the returned function's arguments in the external's arity.

The generator uses `array` for [`OCamlUniformArray<T>`](crate::OCamlUniformArray) when it
can rule out float elements. Otherwise it uses `Base.Uniform_array.t`, which requires
the `base` library. For arrays of floats, use [`OCamlFloatArray`](crate::OCamlFloatArray).

Direct `bool` arguments and results require OCaml 5.2 or newer for `[@untagged]`.

### 8.7 Dune Integration

Add `rlib` so that the generator can use the Rust library. Use the same revision of this fork
for both dependencies. The following paths assume a sibling checkout of `ocaml-interop`.

```toml
[lib]
crate-type = ["staticlib", "cdylib", "rlib"]

[dependencies]
ocaml-interop = { path = "../ocaml-interop" }
ocaml-interop-bindgen = { path = "../ocaml-interop/bindgen" }
```

For library-only builds, you can make the generator optional and gate its binary with
`required-features`.

```toml
[dependencies]
ocaml-interop = { path = "../ocaml-interop" }
ocaml-interop-bindgen = { path = "../ocaml-interop/bindgen", optional = true }

[[bin]]
name = "generate_team_bindings"
required-features = ["bindgen"]

[features]
bindgen = ["dep:ocaml-interop-bindgen"]
```

With that configuration, use `cargo build --features bindgen`. Adjust the dependency paths
for the build directory if Dune copies the manifest. Extend the library rule from
[Part 7](crate::user_guides::part7_build_and_link_instructions) to run the generator after
Cargo builds the library and binary. Include local dependency sources in `deps` so changes
to those crates also regenerate the module.

```lisp
(rule
 (targets libmy_rust_lib.a dllmy_rust_lib.so generated_bindings.ml)
 (deps (source_tree src) Cargo.toml)
 (action
  (no-infer
   (progn
    ; ... build with cargo and copy the libraries, as usual ...
    (with-stdout-to generated_bindings.ml (run target/debug/generate_team_bindings))))))

(library
 (name my_rust_lib)
 (modules) ; generated_bindings.ml belongs to the caller
 (libraries threads.posix)
 (foreign_archives my_rust_lib))
```

Copy the generated file into the directory that uses it.

```lisp
(rule
 (copy rust/generated_bindings.ml generated_bindings.ml))
```

To generate an optional `.mli` interface, have the binary print the result of
`root.render_interface()?` when passed `--interface`. It exposes all declarations and
retains the `external` signatures. Add `generated_bindings.mli` to the same rule’s
`targets`, add this action inside `progn`, and copy the file alongside the `.ml` file.

```lisp
(with-stdout-to generated_bindings.mli (run target/debug/generate_team_bindings --interface))
```

Keep all outputs in one rule so parallel Dune jobs never write to the same Cargo directory.
The generator reads signatures without calling the exported functions or conversions.
It can link without the OCaml runtime because the linker discards unused code. If you see
undefined `caml_` symbols, check for calls into the runtime, `-C link-dead-code`, or exported
symbols that clash with C library names such as `sleep`.

The example uses the default features. If you disable them and use `without-ocamlopt` with the shared
`ocaml-interop-c` core, keep the startup version check from
[section 7.3](crate::user_guides::part7_build_and_link_instructions) and run it before calling
any generated external. When hiding Rust symbols, retain the version check and every native
and bytecode entry point used by the generated module.

### 8.8 Use the Bindings

```ocaml
open Generated_bindings

let () =
  let team = { Types.name = "Analysts"; members = [] } in
  let team = add_member team { name = "Ada"; age = 36 } in
  List.iter (fun { Types.name; age } -> Printf.printf "%s (%d)\n" name age) team.members
```

Run the full example from the repository root with
`opam exec -- dune test -f docs/examples/binding_generation`. It groups the functions
in a separate `Functions` module and checks both empty and populated teams.
