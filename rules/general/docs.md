# Documentation

Docs are written for someone who wants to do a thing.

- No filler sentences. If a sentence can go without losing information, delete it.
- Say it once. Do not restate the previous sentence.
- Prefer concrete nouns and verbs. "The flake pins Rust 1.100" beats "The flake is a nice way to get Rust".
- One idea per sentence.
- No slogans or headline fragments. Write the rule as a sentence with a subject and a verb, not a list of nouns.
- No filler openers: "It's worth noting", "In other words", "Note that".
- Write like a person. No AI tells, padded intros or summaries that repeat the section.
- Do not quote the user's words or reproduce their private examples in public writing.
- The README is for a new user. The docs index is for navigation. Do not turn either into a changelog.
- Lead with general instructions that work on every supported system. Use repository-relative paths, documented options and configurable environment variables instead of personal locations or host-specific defaults.
- Treat Nix and NixOS as one supported environment among the others: show ordinary commands first and add `nix` commands as an alternative. Do not make `nix run` or `nix develop` the only instruction, prerequisite or answer.

## Markdown style

- Apply these rules to Markdown files under `docs/design`.
- Write documentation as short bullet points with one fact per line.
- Keep every prose line to 100 characters or fewer.
- Do not wrap a bullet across lines; shorten or drop the detail.
- Use ordered lists only when the order matters.
- Skip headings, comments and link definitions for bullet format.
- Skip tables, fenced code blocks and frontmatter from the style check.
- Exclude generated Markdown whose first line carries a do-not-edit marker.
- The shared check inspects added and changed lines; migrate old prose when editing.

## One home per fact

Every rule, list and constant has one canonical home. Everything else links to it or derives from it.

- Do not copy a rule into several docs. Link the canonical section.
- Do not copy a list into code and config. Generate one from the other.
- Do not duplicate an enum or constant across crates. Define it once and re-export.
- If a check can enforce a rule, enforce it once in the repository check command or CI instead of restating it in prose.
- Design docs and code comments that state counts, required files, defaults or limits are updated in the change that alters the fact, or link the owning source instead of restating it.

Two copies drift. One source cannot.

## No shadow tables

A shadow table is a second copy of a fact that already has an owner: a parallel enum or constant, a lookup or `match` over keys another table defines, or a local list of names, labels, bounds, defaults or conversions. The owner can be a type, parser, schema, generated metadata or canonical table anywhere in the workspace. Derive, link or call the owner instead; never restate its entries in a consumer.

This applies across the workspace, not only settings and UI. Value labels live on the enum variant with the owning attribute, and conversions live on the type or generated traits (`Display`, `FromStr`); other domains keep their facts on their owning type, parser or table in the same way.

Names, codes and record kinds declared by a script, schema, file format or protocol are owned by the component that decodes or declares them; consumers query that owner instead of keeping a second match, guard list, alias map or category table over the same names (see [one edit point](working-style.md#data-defined-names)).

A repository check rejects duplicated string-keyed mapping tables and literal branches over generated enum spellings where that check exists.

## Generated references

Documentation must stay true without being remembered. Prefer a reference to a single source over a copy of its current state.

- Do not restate generated schema facts in prose. A section list, field list, flag list, default or accepted value belongs in the schema and the generated reference. Link to it instead.
- Regenerate references after changing their source and check that they are current in the normal gate.
- Do not add a second hand-written inventory of settings, flags or defaults. If a page needs one, generate it or link to the generated reference.
