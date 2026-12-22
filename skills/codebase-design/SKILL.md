---
name: Codebase Design
description: Design module boundaries, interfaces, seams and ownership so behavior stays easy to find and test.
---

# Codebase Design

Use this skill when adding a subsystem, moving responsibilities or finding that a change touches too many places.

## Vocabulary

- **Module**: a unit with one responsibility and a small public interface.
- **Seam**: the boundary at which behavior is observed or replaced.
- **Depth**: a module hides more complexity than its interface reveals.
- **Locality**: the code needed to understand a change sits near the change.
- **Owner**: the type or module that owns state and the operations that keep it valid.

## Workflow

1. Name the responsibility and the owner before creating new files or types.
2. Put the interface where callers observe behavior, not where the current implementation happens to live.
3. Keep dependencies pointing toward lower-level policy; do not let shared helpers own domain decisions.
4. Split only when a responsibility, test seam or ownership boundary is real.
5. Check workspace dependency rules and crate layout after moving code.
6. Prefer deleting indirection over adding wrappers that only forward calls.

## Review questions

- Can a caller misuse the interface without a compile or validation failure?
- Is state owned by one type, or scattered across loose parameters and fields?
- Does a test need private access because the seam is in the wrong place?
