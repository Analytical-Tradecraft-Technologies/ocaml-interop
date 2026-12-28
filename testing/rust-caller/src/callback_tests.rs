// SPDX-License-Identifier: MIT

use crate::{ocaml::twice as twice_raw, with_domain_lock};
use ocaml_interop::{
    ocaml, BoxRoot, OCaml, OCamlFloat, OCamlInt, OCamlParam, OCamlRef, OCamlRuntime, ToOCaml,
};
use std::panic::{catch_unwind, AssertUnwindSafe};

ocaml! {
    fn register_late_function(unit: ());
    fn late_function(num: OCamlInt) -> OCamlInt;
}

#[test]
fn test_function_registered_after_a_failed_call() {
    with_domain_lock(|cr| {
        let result = catch_unwind(AssertUnwindSafe(|| {
            late_function(cr, 1i64);
        }));
        let message = *result.unwrap_err().downcast::<String>().unwrap();
        assert!(
            message.contains("'late_function' not registered"),
            "{message}"
        );

        register_late_function(cr, ());
        assert_eq!(late_function(cr, 1i64).to_rust::<i64>(cr), 2);
        // Once found, it is not looked up again
        assert_eq!(late_function(cr, 2i64).to_rust::<i64>(cr), 3);
    });
}

mod many_parameters {
    use super::*;

    ocaml! {
        fn describe_4(a: OCamlInt, b: String, c: OCamlFloat, d: bool) -> String;
        // The names of the parameters can be those of types
        fn describe_10(
            string: String, bool: OCamlInt, c: OCamlInt, d: OCamlInt, e: OCamlInt,
            f: OCamlInt, g: OCamlInt, h: OCamlInt, i: OCamlInt, str: String,
        ) -> String;
    }

    #[test]
    fn test_rust_values_with_many_parameters() {
        with_domain_lock(|cr| {
            let int: BoxRoot<OCamlInt> = 1i64.to_boxroot(cr);
            let text: BoxRoot<String> = "text".to_boxroot(cr);

            let result = describe_4(cr, 1i64, "text", 1.5, true);
            assert_eq!(result.to_rust::<String>(cr), "1 text 1.5 true");
            let result = describe_4(cr, &int, &text, 1.5, false);
            assert_eq!(result.to_rust::<String>(cr), "1 text 1.5 false");

            let owned = "owned".to_owned();
            let result = describe_10(
                cr, &owned, 2i64, &int, 4i64, 5i64, 6i64, 7i64, 8i64, 9i64, &text,
            );
            assert_eq!(result.to_rust::<String>(cr), "owned 2 1 4 5 6 7 8 9 text");
        });
    }
}

#[test]
// Check both T and &T to cover each OCamlParam implementation.
#[allow(clippy::needless_borrows_for_generic_args)]
fn test_rooted_arguments_are_used_directly() {
    /// Tells if the reference that the function receives is the one that was passed.
    fn is_same<RustT, T: 'static>(
        cr: &mut OCamlRuntime,
        arg: impl OCamlParam<RustT, T>,
        original: OCamlRef<T>,
    ) -> bool {
        std::ptr::eq(arg.to_rooted(cr, &mut None), original)
    }

    with_domain_lock(|cr| {
        let root: BoxRoot<OCamlInt> = 21i64.to_boxroot(cr);
        let ocaml_ref: OCamlRef<OCamlInt> = &root;

        assert!(is_same(cr, &root, ocaml_ref));
        assert!(is_same(cr, ocaml_ref, ocaml_ref));
        assert!(is_same(cr, &ocaml_ref, ocaml_ref));
        assert!(!is_same(cr, 21i64, ocaml_ref));
        assert!(!is_same(cr, &21i64, ocaml_ref));

        for result in [
            twice_raw(cr, &root),
            twice_raw(cr, ocaml_ref),
            twice_raw(cr, &ocaml_ref),
            twice_raw(cr, 21i64),
            twice_raw(cr, &21i64),
        ] {
            assert_eq!(result.to_rust::<i64>(cr), 42);
        }
    });
}

#[test]
fn test_integers_that_do_not_fit() {
    const MAX: i64 = i64::MAX >> 1;
    const MIN: i64 = i64::MIN >> 1;

    with_domain_lock(|cr| {
        for n in [MIN, -1, 0, 1, MAX] {
            let ocaml_n: OCaml<OCamlInt> = n.to_ocaml(cr);
            assert_eq!(ocaml_n.to_rust::<i64>(), n);
        }
        for n in [i64::MIN, MIN - 1, MAX + 1, i64::MAX] {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let ocaml_n: OCaml<OCamlInt> = n.to_ocaml(cr);
                ocaml_n.to_rust::<i64>()
            }));
            assert!(result.is_err(), "{n} was converted into {result:?}");
        }

        for n in [i32::MIN, -1, 0, 1, i32::MAX] {
            assert_eq!(OCaml::of_i32(n).to_rust::<i32>(), n);
        }
        for n in [MIN, i64::from(i32::MIN) - 1, i64::from(i32::MAX) + 1, MAX] {
            let ocaml_n: OCaml<OCamlInt> = n.to_ocaml(cr);
            let result = catch_unwind(AssertUnwindSafe(|| ocaml_n.to_rust::<i32>()));
            assert!(result.is_err(), "{n} was converted into {result:?}");
        }
    });
}
