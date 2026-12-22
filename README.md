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

Consumer-facing runtime crates are exposed under the `repo_tools` namespace in `helpers/rust/repo-tools`:

- `repo_tools::config` - configuration builder and derive support.
- `repo_tools::trace` - shared trace implementation covering subscriber and layer setup, console and file logging, optional Chrome Trace Event Format reports, guards, panic hook, filters and frame timing helpers.

### Check configuration

`repo-kit-checks` keeps every check strict by default. Consumers may place overrides in an `xtask.toml` file at the repository root and load it with `Config::load(Path::new("xtask.toml"))`; omitted keys keep their strict defaults, unknown keys are rejected, and a missing file falls back to `Config::default()`. The keys mirror the documented `Config` fields:

```toml
roots = ["crates", "xtask"]
scalability_exempt_prefixes = ["crates/example-test-support", "xtask"]
```

The command-line runner uses `clap`: pass `--config PATH` to load a file and explicit flags to override individual values for one run.

Consumers use the shared `repo_kit_checks::xtask::run` entry point with a small project type implementing `repo_kit_checks::xtask::Project`: `configure` adjusts the loaded configuration (for runtime-generated spellings), `check` adds repository-specific Rust checks, and `command` handles extra commands such as generated documentation. Repositories with no custom checks implement an empty `Project` and keep only the tiny `main` adapter, not a copy of the shared runner, CLI parsing or reporting logic.

### Configuration builder

`Settings::builder()` configures argument loading, default-file generation, dynamic assignments and optional shared trace support:

```rust
let loaded = Settings::builder()
    .args(["app"])
    .write_default_config(true)
    .assign("ui.seen_welcome", "true")
    .trace_with(|settings| {
        TraceOptions::builder()
            .program_name("app")
            .log_dir(settings.paths.data_dir.join("logs"))
            .default_filter("info")
            .trace_filter("debug")
            .target_groups(vec![
                TraceTargetGroup::builder()
                    .name("cpu")
                    .targets(vec!["app::cpu".to_owned()])
                    .build(),
            ])
            .selection(TraceSelection {
                enabled: true,
                record_all: false,
                record_frame: true,
                groups: vec!["cpu".to_owned()],
            })
            .build()
    })
    .load()?;

let settings = loaded.values.settings;
let audit = loaded.audit;
let _guards = loaded.guards;
```

Keep `_guards` alive until shutdown so the daily log writer and optional trace report flush on drop.

- **Default config file:** when the loader falls back to the default path, it creates a missing file from the compiled defaults and adds missing settings to an existing file with their compiled defaults. Existing settings, comments and formatting stay untouched, and CLI, environment or `--set` overrides are never written. Explicit `--config` paths and opt-out callers are never rewritten.
- **Audit trail:** every resolved setting records its dotted key, value and source: dedicated option, `--set`, environment variable, TOML path, compiled default, dynamic builder assignment or default-file creation. `#[config(secret)]` redacts the value while keeping the key and source. Records are held on `Loaded::audit` and flushed once trace initialization completes.
- **Trace runtime:** `repo_tools::trace` installs the panic hook, colored console mirror and always-on plain daily file logging plus the optional Chrome Trace Event Format report, target-group filter, guard lifetime and `FrameTimer`. Daily files are named `<program>-<UTC date>.log` (for example `example-2026-12-20.log`) and rotate on the UTC date boundary; default trace reports include the same UTC date and record microsecond timestamps.

### Migration from local trace modules

Replace a repository-local `trace` module with `Settings::builder()` and `TraceOptions`:

1. Move log names, directories, default filters, trace target groups and trace output paths into `TraceOptions`.
2. Remove the local subscriber, rolling appender, trace layer/writer and panic-hook setup.
3. Keep application frame hooks thin: call `guards.frame_timer().record()` once per frame and forward the returned duration if the host needs it.
4. Replace local config imports with `repo_tools::config` and keep the settings crate's generated methods unchanged.

## Adopting

From the root of a consumer repository, run the bootstrap script from a checkout of this repository:

```sh
bash path/to/repo-kit/bootstrap/bootstrap.sh rust-workspace
```

Bootstrap adds this repository as a submodule at `docs/repo-kit`, writes the managed `AGENTS.md` section, copies missing preset templates, installs missing hooks, sets `core.hooksPath` only when the repository does not already configure it and creates `.repo-kit.toml` recording the preset, template variables, managed files, repo-owned files and local hook paths. Existing files are classified as repo-owned during bootstrap; move local customization into `.repo-kit.toml` or `.repo-kit/checks.d/` before marking them managed.

Rules are edited in this repository. A consumer session that finds a general rule adds it here and updates its pin; see `rules/general/rule-placement.md`.

The consumer helper reports pin and template status and synchronizes both:

```sh
docs/repo-kit/helpers/shell/repo-kit status
docs/repo-kit/helpers/shell/repo-kit sync
docs/repo-kit/helpers/shell/repo-kit sync --check
docs/repo-kit/helpers/shell/repo-kit update
```

`repo-kit update` advances the submodule, rewrites shared workflow pins and runs `repo-kit sync`. Sync renders the previous and new templates with the manifest variables, updates unchanged managed files, keeps local-only edits, three-way merges files changed on both sides with `git merge-file`, refreshes the managed `AGENTS.md` block and reports every created, updated, kept and conflicted path. Conflicts leave markers and exit nonzero. `sync --check` reports drift without writing; `status` and the scheduled outdated workflow report template drift alongside pin lag.

Existing consumers migrate once by running bootstrap to create `.repo-kit.toml`, reviewing the managed versus repo-owned classification, moving local customizations into local hooks or configuration and then committing the first `repo-kit sync` result. Shared shims keep repository wrappers thin: `tools/check.sh`, `tools/format.sh`, `tools/check-rust.sh` and hooks delegate to `docs/repo-kit/helpers/...`; local checks live in `.repo-kit/checks.d/*.sh` and optional local pre-push tests live in `.repo-kit/tests.d/*.sh`.

The pre-push hook calls `helpers/shell/repo-kit check-push`, then the shared `helpers/shell/test.sh` runner. The check blocks pushes to protected branches (`main`/`master`), rejects branches that do not match `<type>/<issue>-<slug>`, blocks a stale repo-kit pin, and refuses to pass when the upstream ref cannot be read. The test runner runs workspace and doc tests for a Rust workspace using `cargo-nextest` when available and runs any `.repo-kit/tests.d/*.sh` hooks.

The shared `commit-msg` hook blocks `feat` and `fix` commits that stage more than five files, so larger changes are split into atomic commits.

## Self-hosting

This repository follows its own rules. Read `AGENTS.md` and run `tools/check.sh` before committing; hooks and CI run the same checks. Nothing in this repository names a consumer repository or contains private information; `helpers/python/hygiene.py` enforces that.

## License

Rules and prose documentation are licensed under CC-BY-4.0. Helpers, scripts, CI definitions and presets are licensed under MIT. See `LICENSE`.
