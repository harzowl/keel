# Testing

Test design follows the observable output.

- Every claim about behaviour needs a reproducible check.
- Keep tests meaningful: cover the failure case the change claims to handle, avoid tautologies and leave no temporary files behind.
- Put tests with the behaviour they prove.
- Property and fuzz tests cover parsers and hostile input where practical.
- Mutation tests cover invariants where practical.
- A test written by an agent is not evidence until it is anchored to a public format, a reproducible observation or another verifiable source.
- A failing test is a finding, not a reason to relax the test.
- End every phase with a concrete user test list and a note on how it moves toward the working goal. Wait for approval before starting the next phase.

## Opt-in test-quality tools

These tools are available in the Rust development shell but are not part of the commit or pre-push hooks:

- Coverage baseline: `cargo llvm-cov --workspace --summary-only`. Use the report to find untested behavior; do not treat a coverage percentage as a target unless the maintainer sets one.
- Mutation tests: `cargo mutants` on the changed boundary or named invariant. Fix surviving mutants or record why the behavior is not worth a dedicated test.
- Property and fuzz tests: use `proptest` for parser and round-trip invariants and `cargo fuzz` targets for hostile input. Fuzzing needs a nightly toolchain and stays opt-in; keep corpus data out of the repository.

Keep regression tests deterministic and keep these deeper runs outside the commit hook.
