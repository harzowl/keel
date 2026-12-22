# Shared skills

This directory holds a small curated set of general agent skills that consumer repositories expose through their project OpenCode configuration. Skills are written for this repository's rules and stay provider-neutral.

## Included skills

- `architecture-decision-records` — durable decisions with context, alternatives and consequences
- `code-review` — spec and standards review of a diff
- `codebase-design` — module ownership, interfaces and seams
- `domain-modeling` — glossary and domain language alignment
- `executing-plans` — dependency-ordered execution with checks
- `git-workflow` — branches, issues, commits and pull requests
- `rust-patterns` — ownership, APIs, errors and module boundaries
- `rust-testing` — unit, integration, doc, property and fuzz tests
- `security-review` — input, path, parser and secret boundaries
- `systematic-debugging` — reproduce, diagnose and prove fixes
- `test-driven-development` — small red-green slices at real seams
- `verification-before-completion` — evidence before completion claims
- `writing-for-agents` — concise instructions and skill documents
- `writing-plans` — ordered plans with dependencies and acceptance checks

## Consumer wiring

The Rust preset template `.opencode/opencode.json` points the project `skills` array at `{{REPO_KIT_PATH}}/skills`. OpenCode combines that array with global skill sources, so consumers inherit these skills without copying files. Keep supporting files beside each `SKILL.md`; relative paths resolve from the skill directory.
