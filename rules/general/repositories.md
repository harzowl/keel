# Repository independence

Repositories governed by these rules are independent publications. A consumer repository refers only to itself and to the pinned shared `repo-kit` repository.

## Scope

Do not mention, link to or quote any other repository in a consumer repository. This covers consumer, sibling, reference, predecessor and template repositories, and includes their names, owner/repository paths, URLs, branches, commit hashes, issue or pull request numbers, crate or package names, file paths, generated output and implementation details.

Apply the rule wherever the repository writes:

- code, comments, tests, fixtures, configuration and generated files;
- documentation and ADRs;
- branches, commit messages, pull requests, issues and review comments.

Do not use cross-project provenance or comparison phrases such as `<other project>-style`, `same as <other project>` or `from <other project>`. Describe the local behavior or rule directly. When a shared rule applies, link to its canonical file in the pinned `docs/repo-kit` submodule instead of citing the project that prompted it.

Third-party dependency crates and public specifications may be named when local code directly depends on them. Do not link to another repository as design, implementation, parity or provenance evidence.

References to the shared `repo-kit` repository are allowed for its rules, helpers, workflows, presets and rollout issues.

## Review

A repository change has no reference to another repository outside the allowed shared `repo-kit` references. Review the diff, generated files, commit message and linked GitHub records for names, links and prose that point at another repository.
