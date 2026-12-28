// SPDX-License-Identifier: MIT

use crate::{twice, with_domain_lock};
use ocaml_interop::{BoxRoot, OCaml, OCamlList, ToOCaml};
use std::panic::catch_unwind;

#[test]
fn test_domain_lock_is_released_after_panic() {
    let result = catch_unwind(|| with_domain_lock(|_| panic!("inside the domain lock")));
    assert!(result.is_err());
    with_domain_lock(|cr| assert_eq!(twice(cr, 10), 20));
}

#[test]
fn test_immediate_values_are_rooted_without_the_domain_lock() {
    with_domain_lock(|cr| {
        let mut list: BoxRoot<OCamlList<String>> = vec!["a".to_owned()].to_boxroot(cr);
        let (nil, number) = cr.releasing_runtime(|| {
            // Replacing the heap value releases its root without the lock.
            list.keep(OCaml::empty_list());
            let nil: BoxRoot<OCamlList<String>> = OCaml::empty_list().root();
            (nil, OCaml::of_i32(2).root())
        });
        assert!(cr.get(&list).is_empty());
        assert!(cr.get(&nil).is_empty());
        assert_eq!(number.to_rust::<i64>(cr), 2);
    });
}

#[test]
fn test_roots_change_between_immediate_and_heap_values() {
    with_domain_lock(|cr| {
        let mut root: BoxRoot<Option<String>> = OCaml::none().root();
        for n in 0..20 {
            // Exercise both transitions and consecutive values of each kind.
            let text = (n % 4 < 2).then(|| format!("text {n}"));
            let kept = root.keep(text.to_ocaml(cr));
            crate::ocaml::gc_compact(cr, ());
            assert_eq!(kept.to_rust::<Option<String>>(cr), text);
        }
    });
}

#[test]
fn test_list_conversion_preserves_mixed_values_through_gc() {
    with_domain_lock(|cr| {
        for len in [0, 1, 20_000] {
            let input = (0..len)
                .map(|n| (n % 4 != 3).then(|| format!("element {n}")))
                .collect::<Vec<_>>();
            let list: BoxRoot<OCamlList<Option<String>>> = input.to_boxroot(cr);
            crate::ocaml::gc_compact(cr, ());
            assert_eq!(list.to_rust::<Vec<Option<String>>>(cr), input);
        }
    });
}
