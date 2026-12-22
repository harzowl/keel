<!-- repo-kit:start -->

## Shared agent rules

Shared rules live in `{{REPO_KIT_PATH}}` as a pinned submodule. Read [`rules/README.md`]({{REPO_KIT_PATH}}/rules/README.md) in order, starting with [`rule-placement.md`]({{REPO_KIT_PATH}}/rules/general/rule-placement.md). Follow [`agent-protocol.md`]({{REPO_KIT_PATH}}/rules/general/agent-protocol.md) on every reply, tool call or edit; it defines the grounding, verification and stop conditions.

Rules that depend on a fact unique to this repository stay in this repository. A general rule belongs in `repo-kit`: add it there in the same task, then update the pin.

Before starting work, run `{{REPO_KIT_PATH}}/helpers/shell/repo-kit status`. If the pin is behind upstream `main`, tell the user and offer `{{REPO_KIT_PATH}}/helpers/shell/repo-kit update`. The pre-push hook blocks a stale pin.

Run `tools/check.sh` before committing. The pre-commit hook formats staged files and runs the fast staged check; the pre-push hook runs the full static check and workspace tests. Shared workflow skills are exposed through `.opencode/opencode.json` from `{{REPO_KIT_PATH}}/skills`. Maintainer pull requests skip hosted check jobs unless the maintainer adds the `ci:run` label; see [`ci.md`]({{REPO_KIT_PATH}}/rules/general/ci.md) for the hosted-check and label rules. Never bypass a hook.

## Project-specific rules

<!-- Add repository-specific rules here. Name the repository-specific fact that keeps each rule local. -->

<!-- repo-kit:end -->
