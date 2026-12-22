---
name: Code Review
description: Review a diff for correctness, repository standards and matching intent before merge.
---

# Code Review

Use this skill to review uncommitted changes, a branch or a pull request.

## Workflow

1. Read the linked issue or request and the repository rules that apply to the touched area.
2. Inspect the full diff and any changed callers or generated files.
3. Review in two passes:
   - Spec: does the change satisfy the requested behavior and include the failing-case coverage?
   - Standards: naming, dependency direction, error handling, docs, checks and test placement.
4. Look for boundary bugs: unhandled input, stale configuration, broken error paths, resource leaks and hidden coupling.
5. Run the relevant checks when the review depends on their result.
6. Report findings with file paths and concrete failure scenarios; separate blockers from suggestions.

## Guardrails

- Do not rewrite code while reviewing unless the user asks for fixes.
- Do not accept a change that weakens a check, test or rule to pass.
- Confirm that generated references and documentation match source changes.
