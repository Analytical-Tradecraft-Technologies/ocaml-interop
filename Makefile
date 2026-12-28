.PHONY: test test-examples test-c test-all bindings

test:
	@echo "Running main crate tests..."
	cargo test
	@echo "Running derive crate tests..."
	cargo test -p ocaml-interop-derive
	@echo "Running binding generator tests..."
	cargo test --locked -p ocaml-interop-bindgen
	@echo "Running OCaml interop inspect tests..."
	cargo test -p ocaml-interop-inspect
	@echo "Running Dune builder tests..."
	cargo test -p ocaml-interop-dune-builder

test-examples:
	@echo "Running rust-caller tests..."
	cargo test -p rust-caller
	@echo "Running ocaml-caller tests..."
	cd testing/ocaml-caller; opam exec -- dune test -f
	@echo "Running two-libraries tests..."
	cd testing/two-libraries; opam exec -- dune test -f
	@echo "--- Running Documentation Examples ---"
	@echo "Running Tuples example (docs/examples/tuples)..."
	cd docs/examples/tuples; opam exec -- dune test -f
	@echo "Running Records example (docs/examples/records)..."
	cd docs/examples/records; opam exec -- dune test -f
	@echo "Running binding generation example (docs/examples/binding_generation)..."
	cd docs/examples/binding_generation; opam exec -- dune test -f
	@echo "Running Variants example (docs/examples/variants)..."
	cd docs/examples/variants; opam exec -- dune test -f
	@echo "Running Polymorphic Variants example (docs/examples/polymorphic_variants)..."
	cd docs/examples/polymorphic_variants; opam exec -- dune test -f
	@echo "Running Noalloc Primitives example (docs/examples/noalloc_primitives)..."
	cd docs/examples/noalloc_primitives; opam exec -- dune test -f
	@echo "Running Executor example (docs/examples/executor)..."
	cd docs/examples/executor; opam exec -- dune test -f
	@echo "--- Finished Documentation Examples ---"
	@echo "Running OCaml interop inspect examples..."
	cargo test -p ocaml-interop-inspect --example basic_usage
	cd inspect/examples/inspect_runtime_example; cargo run

test-c:
	@echo "Running per-version C tests (c/)..."
	sh c/check-vendored-boxroot.sh
	opam exec -- dune build @c/runtest

test-all: test test-examples test-c
	@echo "All tests (crate and examples) completed."

# Regenerates src/c_ffi/generated.rs from c/lib's headers. Needs the pinned
# bindgen-cli and libclang; see c/README.md.
bindings:
	opam exec -- sh c/generate-bindings.sh
