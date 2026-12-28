// SPDX-License-Identifier: MIT

use crate::{twice, with_domain_lock};
use ocaml_interop::{BoxRoot, OCaml, OCamlInt, ToOCaml};
use std::panic::{catch_unwind, AssertUnwindSafe};

#[test]
fn test_domain_lock_is_released_after_panic() {
    let result = catch_unwind(|| with_domain_lock(|_| panic!("inside the domain lock")));
    assert!(result.is_err());
    with_domain_lock(|cr| assert_eq!(twice(cr, 10), 20));
}

#[test]
fn test_roots_need_the_domain_lock() {
    with_domain_lock(|cr| {
        let mut root: BoxRoot<OCamlInt> = 1i64.to_boxroot(cr);
        cr.releasing_runtime(|| {
            let result = catch_unwind(|| {
                BoxRoot::new(OCaml::of_i32(2));
            });
            assert!(result.is_err());

            let result = catch_unwind(AssertUnwindSafe(|| {
                root.keep(OCaml::of_i32(2));
            }));
            assert!(result.is_err());
        });
        assert_eq!(root.to_rust::<i64>(cr), 1);
    });
}
