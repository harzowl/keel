# Git, issues and pull requests

## Before git operations

- Read this file before creating or switching branches, committing, merging or opening pull requests.
- Check the current branch name and its issue link before starting work. Do not rely on a pre-push hook or hosted check to catch a branch or issue mistake later.
- If the repository provides a branch check, run it when creating the branch as well as before pushing.
- If the work has no issue yet, follow the issue rules below before creating the branch.

## Issues

- Create issues the way a human does: same forms, titles and labels. There is no AI-only label or format.
- At the start and end of a task, read the issue that covers the work, update it, and close it only when its exit test passes.
- Track every gap you discover or defer. Resolve it in the task or record it in an open issue before finishing, using an existing issue or a linked follow-up issue. A gap includes a missing capability, an unaddressed edge case, deferred verification, temporary code awaiting replacement, or a finding explicitly left out of scope.
- Do not close an issue while gaps from its scope, acceptance criteria or discussion remain open. Move them to linked follow-up issues first, and name where they are tracked in the closing comment.
- State any remaining gaps and their issue references in the final task or pull request summary.
- Every branch names an existing issue. If no issue exists for the work, create one with the repository's issue forms, titles and labels before branching. If you cannot create one, ask the user for the issue number. Never omit the issue number or invent a placeholder.
- Each pull request names the issue it advances: the body starts with `Closes #<issue>` when the issue is done, or `Part of #<issue>` while work remains.
- Issues and pull requests are public records. Write them so any user can reproduce and understand them. See [security](security.md) for what never belongs in a public issue.

## Labels

- Every repository using these rules keeps only labels in its effective allowlist. The shared `repo_labels.py` reconciler owns the canonical fixed label definitions; repository-local additions are declared in `.github/labels.toml`.
- Repository-local additions are limited to `type:*` and `scope:*` labels and require explicit maintainer approval in the tracked config. Shared fixed labels cannot be removed, renamed or overridden locally.
- Add every missing allowlisted label with its canonical color and description and delete every label outside the allowlist. The shared label reconciler checks and syncs labels through the GitHub API; the scheduled label workflow runs the sync.
- Issue forms, pull request automation and agents reference only allowlisted labels. Agents do not create, apply or rely on a label outside the allowlist without maintainer instruction. `ci:run` is a fixed shared label with the hosted-check meaning in [ci](ci.md).

## Branches

- Branch from the default branch: `<type>/<issue>-<slug>`, for example `feat/42-add-reader`.
- The slug is lowercase words separated by hyphens.
- Do not push to the default branch or protected branches. Open a pull request instead.
- Do not commit or merge directly onto the default branch locally either, unless the user explicitly asks for a local preview. A requested local preview stays local, is never pushed, and does not replace the pull request path.
- Branch types: `build`, `chore`, `ci`, `docs`, `feat`, `fix`, `perf`, `refactor`, `research`, `style`, `test`.
- The shared pre-push helper enforces the protected-branch and branch-name rules. Fix the branch or open a pull request; never bypass the hook with `--no-verify`.

## Pull requests

- Pull request titles use the Conventional Commit header form `type(scope): description`: one of the allowed types, an optional lowercase scope naming the area, and a concise description that starts with a lowercase letter. Keep the title within 72 characters. Use the same types as branches and commits: `build`, `chore`, `ci`, `docs`, `feat`, `fix`, `perf`, `refactor`, `research`, `style`, `test`. Examples: `feat(host): add game setting console commands`, `fix(render): prevent cloud layers from being frustum-culled`, `docs: document review rules`. The shared `pr-title` workflow validates every pull request title, including title edits.
- Open a pull request and continue with independent work. Merge with a rebase merge, never a squash or merge commit. Local merge commits are rejected by the generated `pre-merge-commit` hook and the pre-commit guard when `MERGE_HEAD` exists; rebase branches instead. Set `pull.rebase = true` and `merge.ff = only` in the local Git configuration.
- Do not wait on CI with sleep loops. Continue with independent work; the harness reports completion.
- Merge when the local check has passed and, if hosted checks were requested with `ci:run`, when those checks pass. A pull request that closes an issue is merged only when the issue's done condition is met. A partial pull request says `Part of #<issue>` and leaves the issue open.
- Auto-merge is disabled; merge the pull request yourself once the checks are green.

## Commits

- Do not commit until the user confirms the change works. Present the change and wait, unless the user explicitly authorized autonomous commits for the task.
- Once approved, split the work into atomic commits.
- Plan the commit list before writing code. Each commit has one purpose, one `type(scope)` and a file set you can describe without the word "and".
- Every commit builds and passes its own tests on its own. Never make a later commit repair an earlier one in the same series.
- Keep the file set narrow. A commit that touches several crates is a signal to split. The only exceptions are a coordinated interface change (the signature plus every caller in one step), a workspace-wide rename, or a dependency that the same change requires.
- A `feat` or `fix` commit touches at most five files. Split larger changes into atomic commits; the shared `commit-msg` hook blocks `feat` and `fix` commits that stage more than five files.
- Never bundle:
  - two subsystems;
  - a feature with an unrelated refactor or cleanup;
  - formatting with behaviour;
  - a dependency bump with feature work that does not need it;
  - a feature with the test that exercises it, when the feature can land first;
  - docs or generated records with code, when they can follow.
- Put tests with the behaviour they prove. Put documentation in its own `docs:` commit and generated records in their own `chore:` commit.
- A commit touching dozens of files is presumed non-atomic. Split it, or justify each file group in the body.
- Before committing, run `git diff --cached --stat`. If the staged paths span unrelated subsystems or concerns, unstage everything and split until each staged group answers one question.
- When a change needs several layers, stack the commits in dependency order: data, domain, host integration, tests, docs, records. Each layer lands buildable.
- Commit message format: `type(scope): description`, 72 characters max. The type is one of the branch types, the scope is optional and names the area, not the repository, and the description starts with a lowercase letter. The body is required; say why, not what.
