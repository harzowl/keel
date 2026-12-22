# CI and hooks

- Enable the repository hooks once per clone as the contribution guide describes. A commit or push is valid only if the hooks actually ran.
- Never make a hook not run, or return success without running its checks. That includes `git commit -n`/`--no-verify`, `git push --no-verify`, skip variables such as `SKIP`, `[skip ci]`/`[ci skip]`, a changed `core.hooksPath`, deleting a hook, or editing one into a no-op.
- If a hook fails, fix the cause. If the hook itself is wrong, change the hook in its own commit and explain why.
- The pre-commit hook is the fast local gate: it formats staged files and runs `tools/check.sh --staged`, which checks only staged inputs and skips compile-heavy workspace verification. The pre-push hook adds the full `tools/check.sh` verification, the branch and pin check, and the full workspace test run from the shared test helper. Run both gates locally before merging a change that touches code, and note the result in the pull request when the change merges without hosted checks.
- A pull request authored by an owner, member or collaborator does not run the hosted check jobs by default. Add the `ci:run` label to request the hosted check; adding the label starts the workflows, later pushes keep running them while the label stays on, and removing the label returns to the local-only default.
- Agents do not add `ci:run` unless the maintainer asks. A pull request from anyone else always runs the hosted checks and cannot opt out.
- Never try to skip hosted checks that were requested, and never suppress a warning or bypass a check to make it pass.
- Docs-only changes may skip lint and tests while formatting always runs. The classification allowlist fails closed, so any unrecognized path runs the full job.
- Do not merge until the local check has passed and, when hosted checks were requested with `ci:run`, until those checks pass.
- Local check scripts run the same commands as CI. Keep local and CI tool versions in step.
- Batch related tickets into one pull request so one check covers them.
