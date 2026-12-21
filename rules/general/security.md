# Security and public records

Issues, pull requests, docs, logs, traces and tracked repository content are public unless the repository states otherwise.

## Repository content

- Repository content, including source files, comments, scripts, tests and docs, must not name or assume a developer's local environment: no local filesystem path, home directory, username, host or machine name, desktop session, compositor, local test harness or personal asset location.
- Do not record which machine, GPU, display server or host tools were used for a measurement. State the project-level capability or verification result instead.
- Keep commands portable. Use repository-relative paths, documented command-line options and configurable environment variables instead of personal locations or host-specific defaults.
- Put required local setup in ignored configuration, never in tracked files or comments. Document only prerequisites and commands that work for any user of the project.

## Public records

- Never include local paths, temporary directories, local configuration files, machine-specific values, hostnames, usernames, credentials or personal environment details in issues, pull requests, logs or traces.
- Do not paste local test commands, shell transcripts or private logs. Describe reproduction and verification in project terms.
- A documented project command is allowed only when it is not tied to a local file or directory.
- Never attach private data or files that are not licensed for publication.
- A log or trace intended for sharing contains no local path, user name or private contents.
- Crash reports and minidumps stay local. There is no telemetry.
- Do not echo secrets in tool output or failure reports. Name the file, line and class only.

The hygiene scan rejects local paths, machine-local names, personal-environment phrases, credential shapes and configured repository-specific or personal terms from tracked content. Reviewers check the remaining environment, measurement, harness and portability requirements manually.

## Tracked artifacts

Configure the shared `helpers/python/artifact_policy.py` helper with a repository policy TOML file and run it from the repository check command. The policy lists forbidden path globs and extensions and reviewed binary allowlist entries; each allowlist entry is a repository-relative path with an optional reason. Wildcard allowlist entries need an explicit justification reason.

The check reads `git ls-files` so only tracked paths are inspected; it skips submodule gitlinks and paths no longer present in the working tree. It rejects paths matching the configured globs or extensions and flags tracked files that look binary by NUL bytes, invalid UTF-8 text or known executable magic unless a reviewed allowlist entry names the path. Each offending path is reported once with the matched rule.

The check enforces configured names and an explicit binary review list only. It cannot establish clean-room provenance, prove licensing, detect renamed or encoded game data, inspect untracked or ignored external corpora, or review git history. Maintainers still review parity and licensing evidence manually.
