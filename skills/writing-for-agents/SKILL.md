---
name: Writing for Agents
description: Write AGENTS.md, rules and skill documents that are concise, actionable and grounded in repository facts.
---

# Writing for Agents

Use this skill when adding or editing agent instructions, repository rules, AGENTS.md blocks or skills.

## Principles

1. Put general rules in the shared repository; keep repository-specific facts local.
2. State the action, the condition and the verification in direct language.
3. Prefer one canonical home per rule and link to it instead of repeating it.
4. Separate mechanical checks from review judgment and say which is which.
5. Give examples only when they remove ambiguity.
6. Keep discovered gaps visible as issues rather than hiding them in prose.

## Skill format

- Use a lowercase kebab-case directory under `skills/`.
- Put frontmatter with `name` and a concrete `description` in `SKILL.md`.
- Keep the body a short workflow with guardrails and links to canonical rules.
- Do not include repository names, private paths, assets or unverified claims.

## Verification

- Run formatting, hygiene and repository checks after editing.
- Re-read changed instructions against the code they describe.
