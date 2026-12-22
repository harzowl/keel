---
name: Architecture Decision Records
description: Record durable technical decisions with context, alternatives, consequences and status.
---

# Architecture Decision Records

Use this skill when a choice is hard to reverse, crosses modules or needs future justification.

## When to write an ADR

- Choosing a dependency, format boundary, storage model or concurrency model.
- Accepting a tradeoff that future changes must respect.
- Replacing an earlier decision or recording a decision that constrains several crates.

## Template

1. **Title and status**: short decision name, date or number, and status.
2. **Context**: the forces and constraints that require a decision.
3. **Decision**: the chosen approach in direct terms.
4. **Alternatives**: realistic options and why they were rejected.
5. **Consequences**: benefits, costs, follow-up work and affected rules.

## File conventions

- Store ADRs under `docs/adr/` with ordered numeric filenames.
- Link the ADR from the issue, pull request or design document that relies on it.
- Update or supersede an ADR instead of silently editing history when the decision changes.

See `../../rules/general/docs.md` for documentation placement.
