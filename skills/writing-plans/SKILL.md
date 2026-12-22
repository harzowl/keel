---
name: Writing Plans
description: Turn a multi-step request into an ordered implementation plan with dependencies and verification.
---

# Writing Plans

Use this skill before starting a task that touches several layers, repositories or sessions.

## Workflow

1. Read the issue, governing rules and current code before proposing steps.
2. State the goal, constraints and explicit non-goals.
3. Break the work into small steps that each leave the tree coherent.
4. Note dependencies between steps and which steps can run in parallel.
5. Give every step a concrete verification command or observable acceptance check.
6. Name the files or modules likely to change, and flag open decisions for the user.
7. Keep shared workflow changes in the shared repository and consumer-specific changes in consumers.

## Output shape

- Goal and constraints
- Ordered steps with acceptance checks
- Risks and open questions
- Verification plan

Do not start implementation while plan questions are still blocking.
