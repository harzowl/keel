---
name: Git Workflow
description: Follow the shared branch, commit, issue and pull request workflow without bypassing hooks.
---

# Git Workflow

Use this skill before branching, committing, pushing or opening pull requests.

## Workflow

1. Read `../../rules/general/git.md` and `../../rules/general/ci.md`.
2. Confirm the current branch, issue link and worktree status before editing.
3. Name branches `<type>/<issue>-<slug>` from the default branch and link an existing issue.
4. Stage narrow, atomic commits with `type(scope): description` subjects and a body explaining why.
5. Run the repository check before committing; let the pre-push hook run tests.
6. Open a pull request whose body starts with `Closes #<issue>` or `Part of #<issue>`.
7. Merge with rebase merge after local checks pass and requested hosted checks are green.

## Guardrails

- Never use `--no-verify`, skip hooks or rewrite a failing check into a no-op.
- Update shared repository changes in the shared repository and roll the pin to consumers.
- Leave unrelated user changes untouched.
