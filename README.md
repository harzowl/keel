# Repo Kit

Shared rules, enforcement helpers, reusable CI and bootstrap presets for repositories that want consistent working rules.

`repo-kit` is the canonical home for general rules. A consumer repository keeps only rules that depend on a fact unique to that repository and links the rest from here.

## Layout

- `rules/general/` - language-agnostic rules grouped by concern.
- `rules/<language>/` - language and toolchain rules.
- `helpers/` - shared checks and scripts; the Rust checks, shared runtime crates, Python hygiene scanner, C/C++ checks and shell hooks live here.
- `.github/workflows/` - reusable GitHub Actions workflows. GitHub requires callable workflows here.
- `ci/github/` - issue templates, pull request template, composite actions and workflow documentation.
- `bootstrap/` - script that wires this repository into a consumer repository.
- `presets/` - named compositions of rules, helpers, CI and templates; start with `rust-workspace`.

## Shared Rust crates

Consumer-facing runtime crates are exposed under the `repo_tools` namespace:

- `repo_tools::config` - configuration builder and derive support.
- `repo_tools::trace` - shared trace implementation covering subscriber and layer setup, console and file logging, optional Chrome Trace Event Format reports, guards, panic hook, filters and frame timing helpers.

The `repo_tools::config` builder includes built-in trace support, so a consumer enables full tracing through configuration and uses the same trace implementation instead of maintaining a repository-local trace module.

## Adopting

From the root of a consumer repository, run the bootstrap script from a checkout of this repository:

```sh
bash path/to/repo-kit/bootstrap/bootstrap.sh rust-workspace
```

Bootstrap adds this repository as a submodule at `docs/repo-kit`, writes the managed `AGENTS.md` section, copies missing preset templates, installs missing hooks and sets `core.hooksPath` only when the repository does not already configure it.

Rules are edited in this repository. A consumer session that finds a general rule adds it here and updates its pin; see `rules/general/rule-placement.md`.

The consumer helper reports whether the pinned submodule is current:

```sh
docs/repo-kit/helpers/shell/repo-kit status
docs/repo-kit/helpers/shell/repo-kit update
```

The pre-push hook calls `helpers/shell/repo-kit check-push`. That shared helper blocks pushes to protected branches (`main`/`master`), rejects branches that do not match `<type>/<issue>-<slug>`, blocks a stale repo-kit pin, and refuses to pass when the upstream ref cannot be read.

## Self-hosting

This repository follows its own rules. Read `AGENTS.md` and run `tools/check.sh` before committing; hooks and CI run the same checks. Nothing in this repository names a consumer repository or contains private information; `helpers/python/hygiene.py` enforces that.

## License

Rules and prose documentation are licensed under CC-BY-4.0. Helpers, scripts, CI definitions and presets are licensed under MIT. See `LICENSE`.
