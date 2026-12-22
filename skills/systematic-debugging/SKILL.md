---
name: Systematic Debugging
description: Diagnose a bug or failing test by reproducing it, finding the root cause and proving the fix.
---

# Systematic Debugging

Use this skill before proposing a fix for a bug, test failure, crash or unexpected behavior.

## Workflow

1. Reproduce the failure with the smallest command or test that shows it.
2. Read the failing path, the error and the surrounding state before changing code.
3. Form one explicit hypothesis about the root cause.
4. Test the hypothesis with a targeted experiment or assertion; do not patch symptoms.
5. Add a regression test that fails before the fix and passes after it.
6. Make the narrow fix, then run the focused test and the shared repository check.

## Rules

- No fix before the failure is reproduced and understood.
- Compare the working and failing paths when the cause is not obvious.
- Keep instrumentation temporary and remove it before finishing.
- When several fixes are possible, choose the one that fixes the cause and removes the failing condition.
- Report the root cause, the change and the verification evidence.
