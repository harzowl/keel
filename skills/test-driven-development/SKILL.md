---
name: Test-Driven Development
description: Build features and fixes test-first with small red, green and review cycles at agreed seams.
---

# Test-Driven Development

Use this skill for feature work or bug fixes where behavior can be exercised through a public interface.

## Loop

1. Identify the seam and the observable behavior with the user before writing tests.
2. Write one failing test for one slice of behavior and run it to confirm it fails for the right reason.
3. Implement the smallest change that makes the test pass.
4. Run the focused test and nearby tests.
5. Review the change, then repeat with the next slice.

## Guardrails

- Write tests before implementation, one vertical slice at a time.
- Do not add speculative tests for behavior that is not being built.
- Keep expected values from an independent source: a known literal, worked example, spec or recorded observation.
- Do not mock internal collaborators or assert private implementation details when the public boundary can be tested.
- Keep refactoring after the red-green loop, not mixed into it.
- Run the repository check before claiming the task is complete.
