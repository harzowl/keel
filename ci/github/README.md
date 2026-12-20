# GitHub CI templates

GitHub requires reusable workflows to live under `.github/workflows/`, so the callable workflows live there:

- `format.yml`
- `lint.yml`
- `tests.yml`
- `pr-title.yml`
- `hygiene.yml`
- `outdated.yml`
- `labels.yml`

Consumers call them with `uses: harzowl/repo-kit/.github/workflows/<name>@<pinned-ref>`.

This folder holds the rest of the GitHub-facing material: issue templates, the pull request template and the composite action for installing formatting tools. Bootstrap copies issue templates only into repositories that do not already have their own.

The composite action is optional; the reusable format workflow installs the same pinned tools directly.

The preset caller templates implement the maintainer CI opt-in: pull requests from owners, members and collaborators skip hosted check jobs unless they carry the `ci:run` label, while other pull requests always run. The label is added explicitly by the maintainer; agents do not add it on their own.

The weekly outdated-pin caller must grant `contents: read` and `issues: write` so it can open or update the single pin issue.

The weekly label caller must grant `contents: read` and `issues: write`. It reconciles repository labels to the shared allowlist plus maintainer-approved `type:*` and `scope:*` additions in `.github/labels.toml`.
