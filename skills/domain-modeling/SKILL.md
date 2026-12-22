---
name: Domain Modeling
description: Keep domain language, types and glossary terms aligned as code and documentation evolve.
---

# Domain Modeling

Use this skill when naming concepts, resolving ambiguous terms or aligning code with documented domain language.

## Workflow

1. Read the repository glossary and nearby module docs before naming a new concept.
2. Identify whether the concept is a value, entity, event, command or external format record.
3. Use the domain term consistently in types, functions, tests, errors and docs.
4. Record a term in `GLOSSARY.md` when it is repeated, disputed or easy to confuse.
5. Keep external format names distinct from internal model names when translation happens at a boundary.
6. Update the glossary and docs in the same change when a concept is renamed.

## Guardrails

- Do not introduce synonyms for the same domain concept without a reason.
- Do not leak transport or persistence details into domain type names.
- When a term is unconfirmed, mark it as inferred until evidence supports it.
