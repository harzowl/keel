<!-- keel:start -->

## Shared agent rules

Shared rules live in `{{KEEL_PATH}}` as a pinned submodule. Read [`rules/README.md`]({{KEEL_PATH}}/rules/README.md) in order, starting with [`rule-placement.md`]({{KEEL_PATH}}/rules/general/rule-placement.md). Follow [`agent-protocol.md`]({{KEEL_PATH}}/rules/general/agent-protocol.md) on every reply, tool call or edit; it defines the grounding, verification and stop conditions.

Rules that depend on a fact unique to this repository stay in this repository. A general rule belongs in `keel`: add it there in the same task, then update the pin.

Before starting work, run `{{KEEL_PATH}}/helpers/shell/keel status`. If the pin is behind upstream `main`, tell the user and offer `{{KEEL_PATH}}/helpers/shell/keel update`. The pre-push hook blocks a stale pin.

Run `tools/check.sh` before committing. The pre-commit hook formats staged files and runs the fast staged check; the pre-push hook runs the full static check and workspace tests. Shared workflow skills are exposed through `.opencode/opencode.json` from `{{KEEL_PATH}}/skills`. Maintainer pull requests skip hosted check jobs unless the maintainer adds the `ci:run` label; see [`ci.md`]({{KEEL_PATH}}/rules/general/ci.md) for the hosted-check and label rules. Never bypass a hook.

## Project-specific rules

<!-- Add repository-specific rules here. Name the repository-specific fact that keeps each rule local. -->

<!-- keel:end -->
