---
name: Executing Plans
description: Execute an approved implementation plan in dependency order with checks at each step.
---

# Executing Plans

Use this skill to carry out an approved plan in the current workspace.

## Workflow

1. Read the plan and confirm the current branch, issue link and worktree state.
2. Work in dependency order; finish one coherent step before starting the next.
3. Run the step's verification command as soon as the step is complete.
4. Keep commits atomic and split unrelated changes.
5. Update the plan or stop when a step reveals a wrong assumption.
6. Re-read changed callers and generated files before moving on.

## Stop conditions

- The plan conflicts with repository rules or the user's current instruction.
- A required check fails for an unexplained reason.
- A step needs a decision outside the approved scope.
- A shared repository change requires a consumer rollout.

Report the stopping point and the evidence instead of continuing on assumptions.
