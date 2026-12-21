# Working style

- Never assume. Verify claims against the source of truth: the code, data, raw response or configuration. State what is unverified and what would prove it; never present an inference as a finding.
- Fix the class, not the instance. Find every place that shares the cause and fix them together.
- Prefer existing patterns and maintained libraries over new abstractions. Do not build for hypothetical future use.
- Make the smallest maintainable change that solves the actual request.
- No duplicated logic. Shared helpers live in one owner, not copied into callers.
- Do not make local copies of a subsystem. Build the shared API and share it.
- Keep context focused: narrow searches, targeted reads and capped output. Read enough surrounding code to follow the existing pattern.
- Correct the user when they are wrong, and give reasons.
- When asking a design question, include a concrete code example for each option when one clarifies the choice.
- At the start and end of a task, read the issue that covers the work, update it, and close it only when its exit test passes.

## Never guess

- A behaviour with no source stays visible as a gap and an issue. Never fill it with a plausible guess.
- Every numeric constant has a source: a public documented default, a confirmed formula, or a recorded measurement. Mark provisional values and track them. No round-number guesses.
- Verify APIs, commands, settings, fields and format details against the code and source documentation instead of trusting plausible names.
- Check that errors are propagated or handled intentionally and that fallbacks are not presented as verified facts.

## One edit point

A fact has one definition. Adding or changing a command, record kind, action,
enum member or format field should require editing its definition, not also
synchronizing a separate central list, metadata switch or parallel field list.

- Hand-maintained registration lists are shadow tables. Register commands,
  handlers and similar items from their definitions with a derive macro or
  compile-time discovery mechanism instead of keeping a second list of type,
  command or opcode names.
- Put names, prefixes, defaults, numeric codes and simple lookups on the owning
  type or a descriptor beside it. Consumers ask that owner instead of repeating
  switches over the same enum.
- Generate mechanical field work such as row indices, defaults, combine
  operations and signature mappings from one declarative field list or macro.
  Do not repeat the same field names across several functions.
- A central dispatcher routes by kind or code; keep each arm small. Move
  substantial per-kind decode, resolve or execute behavior into the owning
  module or handler and leave the dispatcher as lookup plus call.
- Every command, action or similar dispatchable operation uses the repository's
  canonical declaration mechanism for its metadata, name, aliases, argument
  schema, parsing, dispatch and registration. Do not add a parallel definition
  path for one operation — no standalone handler registration, bespoke parser,
  hand-written argument list or one-off name or dispatch special case. When the
  canonical declaration cannot express an operation, extend the declaration
  mechanism and migrate existing operations instead of adding an alternative
  path.
- An operation that is not implemented yet may carry a declaration through the
  same mechanism in an explicit non-runnable state. It keeps the same metadata,
  name, aliases and argument schema, does not register a runnable handler, and
  prevents scripting, console or CLI execution while reporting the repository's
  normal not-implemented outcome instead of treating it as unknown.
- Review: every operation traces to one canonical declaration, with no parallel
  registration, parser, metadata or dispatch path.
- Registrations reject duplicate codes, names and handlers, and carry a test or
  repository check proving completeness.

### Schema and codec ownership

A structural schema, record layout or field declaration has one canonical owner
that defines its fields, order, types and widths. Validation, decoding and
extraction, encoding, diagnostic labels, completeness tests and generated
artifacts derive from that owner. A parallel validator, extractor, skip table or
test-only schema is a [shadow table](docs.md#no-shadow-tables).

- Generate mechanical schema, reader, extractor and validator code from the
  single declaration with the repository's declaration, attribute/derive or
  build-generation mechanism. Hand-write only genuine special behavior, and
  read it through the owner instead of restating field names, order, types or
  widths.
- Default names, labels, widths and metadata from the owning identifier or enum
  variant; annotate only spelling, format or type-width exceptions.
- Treat external declarations or metadata supplied at runtime as boundary input
  validated against the owner, not as a second definition. Keep unknown values
  explicit or lossless when the format policy requires forward compatibility.
- Use owner-provided type and width information when skipping or ignoring
  fields; never assume a field is one value wide.
- Cover the owner and its failure paths with completeness and drift tests:
  wrong name, type or order, missing or extra fields, unknown types and
  malformed records.
- Review: if a field is added, renamed, reordered or retyped, how many
  hand-written definitions must change? More than one means the layout is not
  single-source.

### Data-defined names

Names, codes and record kinds declared by a script, schema, file format or
protocol are owned by the component that decodes or declares them. The owner
provides their typed identity, classification and metadata; consumers query
that type, descriptor or registry. A string-keyed match, guard list, alias map,
display-label table or category table over the same keys is a
[shadow table](docs.md#no-shadow-tables).

- Put classification, schema, placement, render, alias, display-label and
  dispatch metadata on the owner's declaration or descriptor.
- Model closed sets with an owner type where practical so missing metadata is a
  compile error. Default names and labels from the owning identifier or variant;
  annotate only spelling or format exceptions.
- Collapse existing duplicate tables into one shared owner, migrate all callers
  together and delete the duplicates; do not add another list to fix drift.
- Keep unknown names as an explicit unknown or unsupported state or a lossless
  raw value, observable through a diagnostic, warning, counter or test. Do not
  collapse unknown, unsupported and intentionally ignored into one catch-all
  category.
- Give every table over external or script-defined keys a completeness test
  against observed or generated owner keys. A non-zero category count is not a
  completeness check; report every unknown key with its source and count.
- The owner itself, boundary adapters, parsers, generated metadata and tests
  may use literal names; a consumer may switch exhaustively over an owner enum
  without repeating wire names.
- Review: does this change add or keep a string-keyed match, guard list, alias
  map or category table over keys another schema, parser, type or descriptor
  already owns? If yes, move the metadata to that owner and query it instead.

## Temporary and debug code

- Track every temporary, diagnostic or debug-only path in an issue before it lands. The issue names the removal condition and the replacement.
- Mark the site with `TODO(#issue):` when it is easy to miss. Keep the marker short; the issue carries the reasoning.
- This covers debug keys, debug formats, fixed cameras, fallbacks, diagnostic overlays and test-only shims in production paths.
- When the replacement lands, delete the path and close the item in the same or a directly linked change.
- A shortcut that survives is promoted explicitly in a design or ADR, not left silent.

## Transitions

- Make transitions hard to break. When a mode adds components or state, removing the mode must remove all of it, in both directions. Exercise the on to off and off to on path.

## Warnings and failures

- A warning or error is fixed or tracked in an issue. "Pre-existing" is not a reason to ignore it.
- If a warning is real but out of scope, open an issue with the command, full output and commit, then link it from the change.
- Do not suppress a warning or bypass a check to make it pass.
- Never edit `xtask`, check configuration, rule files or other guidance settings to add a workaround for a finding. Checks and rules are added for a reason: fix the code, or use an explicit reviewed exception only where the rule provides one. Do not disable, weaken or exempt a check to reach green.

## Approval

- Do not commit until the user confirms the change works. Present the change and wait, unless the user explicitly authorized autonomous commits for the task.
