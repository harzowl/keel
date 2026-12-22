---
name: Verification Before Completion
description: Require concrete command results before claiming work is complete, fixed or passing.
---

# Verification Before Completion

Use this skill whenever about to report that a change is done, fixed, passing or safe to merge.

## Checklist

1. Identify the commands that prove each claim: format, shared checks, build, tests or a targeted reproduction.
2. Run the commands against the final working tree, not an earlier intermediate state.
3. Read the output and exit status. Do not infer success from partial output.
4. Confirm generated files and docs are in sync with their source.
5. Report exact commands and results, plus any unverified gap.
6. Never bypass a hook or suppress a warning to make the result look green.

## Reporting

- State what was verified and what remains unverified.
- Distinguish local checks from hosted checks.
- If a check failed, report the failing test or rule and its cause.
- Only claim completion after the evidence is in hand.
