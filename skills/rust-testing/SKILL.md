---
name: Rust Testing
description: Write and run Rust unit, integration, doc, property and fuzz tests using the repository verification pipeline.
---

# Rust Testing

Use this skill when adding tests or changing Rust behavior.

## Workflow

1. Read `../../rules/general/testing.md` and the relevant language rules before choosing the test level.
2. Test observable behavior at a public seam. Keep expected values independent of the implementation under test.
3. Put tests beside the behavior they prove. Add a regression test for each fixed bug and cover the failing case first.
4. Run focused tests while iterating, then run the repository check and full test command before completion.
5. Use the pre-push test helper for workspace and doc tests; do not duplicate the same command in the commit hook.
6. For parsers and hostile input, add deterministic boundary tests and use property or fuzz tests as opt-in deeper checks.
7. Keep test data synthetic or generated. Never commit real assets, saves, captures or private corpus files.

## Evidence

- Report the exact commands run and whether they passed.
- A test written by an agent is not proof of retail behavior until anchored to a format, spec or reproducible observation.
- A failing test is a finding. Fix the cause; do not relax the assertion to reach green.
