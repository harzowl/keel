# Function ownership

Choose the owner before writing a function. Do not add a namespace struct just to group helpers.

- Put a method on a type when it constructs that type, reads or mutates its state, enforces an invariant, or needs private access.
- Put a private free function in the owning module when it is a pure transform, one-purpose helper, parser or codec step, or operates on foreign/primitive types without needing private access.
- Put shared behavior in the owning crate's public API instead of copying it into a caller.
- Keep framework systems and subsystem entry points as module-level functions that take their framework inputs; do not wrap them in a resource struct just to look object-oriented.
- Trait implementations and extension traits own shared contracts and adapters. Inherent implementations own constructors and behavior specific to the type.
- Helpers that touch a type's internals stay beside that type's module or in the owning subsystem.
- Consolidate duplicate lookup paths for the same type behind one owner or shared helper.

## Owner-first rule

A crate-visible free function (`pub`, `pub(crate)`, `pub(super)` or `pub(in ...)`) whose first parameter is a workspace-local type is behind the wrong owner. Local means a struct, enum, union or type alias declared in the scanned workspace roots. The first parameter fails when it is `T`, `&T` or `&mut T`, regardless of the return type: a foreign or framework return such as a Bevy `Transform` or a primitive does not make the free function acceptable. Move the operation to an inherent method or associated function on the type when legal, a role-named owner in the calling layer, or an extension trait.

Construction, mutation and owner-first receiver ownership are one rule:

- **Construction ownership:** a crate-visible free function whose success type is a local type, or a standard collection (`Vec`, `VecDeque`, `HashSet`, `BTreeSet`, `HashMap`, `BTreeMap`) containing a local element, key or value fails. `Result` and `Option` are unwrapped first and error types are ignored. Move it to an associated function on the returned type (`Catalog::load`) or the owning aggregate; a raw collection loader beside an aggregate that already owns the collection is either folded into the aggregate or made private.
- **Mutation ownership:** a crate-visible free function whose first parameter is `&mut T` for local `T` fails; make it a method on `T` or another valid owner.
- **Owner-first receiver ownership:** a crate-visible free function whose first parameter is local `T`, `&T` or `&mut T` fails even when it returns a foreign type. When construction and receiver ownership overlap (for example `load_catalog(root: &DataRoot) -> Catalog`), either placement is valid: `Catalog::load(root)` or `root.load_catalog()`.
- **No namespace structs:** a crate-visible associated function without a receiver on local type `T` that returns or contains a different local type `U` fails; move the function to `U`'s owner instead of grouping constructors on a namespace struct. Returning `Self`/`T` or a primitive/foreign type passes, and `impl Trait for T` is exempt because trait implementations own shared contracts.

Private (`Visibility::Inherited`) free functions remain manual review and are not flagged mechanically in this first check. Genuine framework systems and parser/codec entry points keep free functions and use narrow reviewed path-prefix exemptions (`ownership_exempt_prefixes`) scoped to the owning module or crate, never whole repositories or broad directories. An explicit temporary baseline that disables `check_function_ownership` is the other exception and must carry a tracked removal plan.

"Pure utility" and "codec helper" mean operations over foreign or primitive inputs such as `&[u8]`, `&str`, numbers or framework wrappers (`Res`, `ResMut`, `Query`). They do not exempt helpers whose first parameter is a local owner. Local-owner-first parser helpers become methods on their reader/parser owner or use a narrow parser-module exemption.

## Cross-crate owners

A workspace-local type may be defined in another crate. The orphan rule forbids an inherent `impl` for that type in the calling crate, so do not claim `impl T` is legal there. Accepted placements are:

- move the behavior to the defining crate's public API when it belongs to the type (an inherent method or associated function in the defining crate);
- create a role-named owner in the calling layer when the operation combines related values, such as `Camera { position, orientation }` with `Camera::transform(&self)`;
- add an extension trait in the calling crate for an adapter from a foreign/workspace type to a caller-local or framework type, called as `position.to_bevy_transform(...)`.

Do not introduce dependency cycles or make a core crate depend on a render, UI or framework crate just to host a method.

## Mechanical check

`repo-kit-checks` implements this rule for crate-visible free functions and associated functions. It resolves local type references through module paths and `use` imports when possible, skips generic type parameters that shadow local type names, and handles duplicate type names across modules and crates. It skips tests, examples, benches, test-support paths and `#[cfg(test)]` items. Macro-generated types, re-exports and unresolved type aliases are blind spots for static source scanning; aliases declared in the workspace count as local type names, while an alias hiding another type is resolved only by its declared name.

`check_function_ownership` is enabled by default. Narrow reviewed path prefixes through `ownership_exempt_prefixes` in `xtask.toml` (or the corresponding `Config` fields) and explicit temporary baselines are the only exceptions. The check does not check public raw collection fields, lookup or normalization drift, or grouping functions whose parameters are loose primitives.
