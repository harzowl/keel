# Directory layout

Directories group files by one cohesive subsystem, domain or function. When a directory grows past a small, readable file budget or contains unrelated file families, split it into subdirectories named for the domains it contains and keep the parent directory as the owner/index. Do not organize source files into numbered chunks such as `ai_1.rs`, `combat_2.rs` or `unused_3.rs`; group by domain first. If a generated file-size cap requires chunking, keep the chunks under a semantic subsystem directory and document the generator exception.

Test directories follow the same domain grouping as the code they test. Do not split a chronological record collection (for example numbered ADRs), a single cohesive data/fixture set or a file paired with its same-named subdirectory merely to satisfy a file count. Exceptions are explicit and reviewed.

## Review conditions

- A directory over the configured direct source-file budget emits a warning recommending a semantic split into subdirectories rather than extra files in the same directory.
- Four or more sibling files sharing a numbered stem (`<stem>_<number>.<ext>`) are split by domain or covered by an explicit reviewed exemption.
- New tests live under the directory matching their production domain instead of accumulating as unrelated files in one flat test folder.
- Parent `mod.rs` files keep public exports and module paths stable after a move; files move with history where practical.
- Every exemption in `directory_layout.toml` names a chronological collection, fixture/data set or generated output and has a reviewable reason.

## Enforcement

`helpers/python/directory_layout.py` warns when a directory exceeds the direct source-file budget, fails on numbered sibling chunks, and honors configured exemptions. Consumers enable it with a `directory_layout.toml` configuration and run it from their repository check command.
