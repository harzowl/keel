# Encapsulation

## Public construction and defaults use a builder

Public library construction with two or more inputs exposes a `bon` builder as its public API instead of positional constructors and hand-written consuming-`self` chains. Use `#[derive(bon::Builder)]` for named/defaulted construction and `#[bon::bon]` method builders for fallible or validating domain operations a derive cannot express. For builder structs with required fields, add top-level `#[builder(start_fn = new)]` and mark every required field `#[builder(start_fn)]` so callers use `Type::new(required_args...).optional(...).build()`; do not hand-write `fn new` or custom builder wrappers. Do not construct a builder type with a direct struct literal in production code. A struct with no required fields provides an explicit `impl Default` delegating to `Self::builder().build()` and callers use `Type::default()`; do not derive `Default` on a builder type and do not use empty `builder().build()`/`new().build()` chains at call sites. Required inputs stay required and are enforced at compile time. A required nullable `Option<T>` input uses `#[builder(required)]` so its setter accepts the `Option` directly; genuinely optional members use `maybe_<field>` or bon's conditional-building patterns instead of branching around a setter before `build()`. Optional tuning comes from an owning policy type whose `Default` holds the owner's defaults. Use bare `#[builder(default)]` when the intended default is exactly `Default::default()` and `#[builder(default = <owner expression>)]` when the owner defines a different value; callers set only deliberate overrides and never import or repeat the owner's default constants. Raw constructors that accept tuning parameters stay private or crate-private.

Bounded services, workers and queues follow the same construction rule.

### What makes a default good

A builder input may have a default only when the default is all of the following:

- **Safe and bounded by default:** omission must not enable recurring work, callbacks on every tick or event, background threads, retries, subscriptions, I/O or other unbounded side effects. Bounded one-time initialization expected as part of construction may stay on.
- **Useful minimum:** the built value must be valid and usable without more configuration. Do not default essential behavior off so that a normal construction silently does nothing.
- **Intent-aligned:** the default must be what the domain normally means when the caller has no reason to choose. If the caller must decide from context, the input is required, not defaulted.
- **Owner-defined and single-sourced:** the value comes from the owning type's `Default`, policy type or an explicit owner expression. Use bare `#[builder(default)]` when the field type's default is deliberately the intended owner default, and `#[builder(default = <owner expression>)]` for a custom owner value. Do not rely on accidental `Default::default()` values such as `0`, `false` or an empty string, and do not duplicate the default in the constructor body.
- **Explicit and tested:** the builder documentation states what omission does, and a test covers construction without that setter.
- **Migration-stable unless intentionally corrected:** normal migration preserves the old effective default. If an old default violates these criteria, correct it in the same change, document the behavior change and update the tests rather than carrying a bad default forward.

For example, a script task may default one bounded creation run on while keeping per-tick and per-event execution off: `on_create = true`, `on_update = false`, `on_event = false`. The first makes the built value useful; the others keep recurring work opt-in.

Whether a default is bounded, useful, intent-aligned and owned by the right type is review policy. Mechanical checks enforce only the parts a scanner can prove; the language rule names the enforced conditions and the check.

## Service lifecycle and APIs

Bounded services, workers and queues have explicit shutdown, join and cancellation semantics. Operations return meaningful results rather than constant success booleans. Public APIs do not expose raw synchronization guards; return an owned snapshot or scope access through the owner.

## Do not expose implementation constants

Defaults, retry counts, queue capacities, cache limits, timeouts, tuning values, layout facts and internal asset paths stay private to their owner or behind owner methods. Expose behavior, a defaulted builder, a `Default` policy or metrics instead. Do not expose free public constants. Type-owned associated constants are limited to immutable value identities such as `ZERO`, `IDENTITY`, `ALL`, generated metadata and wire signatures.

## Cohesive state ownership

A type owns one cohesive responsibility: its fields and methods change for one reason and serve one lifecycle, caller or mechanism. Field count and container grouping are configured review triggers, not standalone proof of a defect. Split when a field group has its own operations, invariants, caller or test seam; keep a large type together when its fields form one record, configuration or cohesive mechanism.

- **Splits name cohesive components.** Every extracted record owns a cohesive responsibility and behavior or invariants, never a passive field bag. A large flat record stays flat unless a field group has its own responsibility; scalar fields may stay beside nested domain values.
- **Prefer shared records for duplicated shapes.** When two domain records declare the same field set or overlap heavily, consider extracting the shared fields into one record and composing it into both, or reuse one type, to reduce copy-paste. The repository check reports these overlaps as non-fatal suggestion-tier notes for review; they do not fail the check.
- **Coupled state shares one owner.** Fields that must be validated, updated, reset or defaulted together stay private in one owner whose transitions enforce every cross-field invariant. Callers do not mutate a subset or reconstruct the state inline. Model exclusive lifecycle modes and their payload in one enum or state type rather than parallel `Option`, boolean or flag fields; follow [Rust style](../rust/style.md#rust-style) for closed sets and named structures.
- **Resources and logical state have separate owners.** Threads, handles, queues, locks, files and cleanup duties have one lifecycle owner. Mutable progress or domain state belongs in a separate owner when it has a different lifetime or no cleanup duty. `Drop` or shutdown touches only the resources the type owns; follow [service lifecycle and APIs](#service-lifecycle-and-apis).
- **Immutable policy stays separate from runtime state.** Configuration, limits, tuning and policy fixed at construction stay separate from counters, cursors, generations, phases and errors that change during use. Resets, snapshots and transitions operate on runtime state rather than copying or reconstructing policy values; follow [service defaults belong behind a builder](#service-defaults-belong-behind-a-builder).
- **Coordinators compose owners.** A coordinator may own handles to sub-owners and sequence their calls, but it must not expose mutable access to sub-owner fields or duplicate their transition logic. Expose narrow operations or immutable snapshots instead.
- **Do not extract passive field bags.** Name an independent operation or invariant enforced by the extracted owner, and show that the owner can be tested without constructing the parent's resources. A wrapper with exposed fields and no behavior is not a real split.
- **Review:** name the type's single responsibility and show its field groups do not have independent reasons to change; point to the one place enforcing each cross-field invariant; list every field touched by `Drop` or shutdown; identify fields that never mutate after construction; and name an independent operation for each split owner. The shared check reports configured field-count and container-family triggers as review prompts and reports near-duplicate records as suggestion-tier sharing ideas; whether a split has one responsibility, whether a record is a genuine boundary and whether sharing is the right owner remain manual review.

### Ownership examples

Separate worker resources from request state:

```rust
struct RequestState {
    key: Option<Key>,
    generation: u64,
    retries: u32,
    last_error: Option<String>,
    phase: Phase,
}

struct Service {
    policy: ServicePolicy,
    state: RequestState,
    worker: Worker,
    mailbox: Mailbox,
}
```

`RequestState` owns its transitions and invariants and can be tested without starting a worker. `Service` sequences state changes and resource calls; `Drop` stops and releases only the worker and mailbox.

Split indexed stores out of an aggregate facade:

```rust
struct CellStore {
    cells: Arena<Cell>,
    by_form: HashMap<FormHandle, CellHandle>,
    grid_cells: HashMap<GridKey, Vec<CellHandle>>,
}

struct GameData {
    cells: CellStore,
    references: ReferenceStore,
}
```

Each store owns its arena, lookup and indexes together. The aggregate delegates to the store instead of reimplementing index maintenance or exposing mutable index fields.

Separate a session coordinator from focused player and clock owners:

```rust
struct PlayerState {
    cell: CellHandle,
    character: Character,
    rotation: Rotation,
}

struct SessionClock {
    game_hour: f32,
    days_passed: u32,
    play_time: f64,
}

struct GameSession {
    player: PlayerState,
    clock: SessionClock,
    weather: WeatherState,
    script: ScriptRuntime,
}
```

`GameSession::step` remains the coordinator; pure player and clock transitions can be tested without constructing the world and physics.

Separate immutable policy from mutable runtime state:

```rust
struct WorkerPolicy {
    capacity: usize,
    timeout: Duration,
    max_retries: u32,
}

struct WorkerState {
    retries: u32,
    last_error: Option<String>,
}

struct Worker {
    policy: WorkerPolicy,
    state: WorkerState,
}
```

Model exclusive modes with their payload in one state value:

```rust
enum TransferState {
    Idle,
    Active { progress: f32 },
    Completed(Result),
    Failed(Error),
}
```

### Valid non-splits

- **Data snapshot:** a resolved per-frame record such as `FrameLook` is one value, not a state machine.
- **Assembled output record:** a scene snapshot, extraction result or load content record may stay flat when its fields are consumed together.
- **Metrics record:** counters with one responsibility such as `LoadStats` stay together.
- **Configuration or data record:** a settings struct or transfer object is one cohesive value.
- **Already composed owner:** an editor or runtime state that owns input, output, history, camera, timing and HUD owners is the desired shape.
- **Cohesive private state machine:** a simulation state may have many fields when all transitions and invariants have one authority.
- **Generated parameter bundle:** a query or request bundle generated by a framework is not owned mutable state.
- **One-time initialization:** a constructor may write several `None` or `0` fields for one private state value; only repeated cross-call updates or missing invariants are findings.

Invalid extraction:

```rust
// Bad: only field count was reduced; the wrapper owns no behavior or invariant.
pub(crate) struct WorkerFields {
    pub(crate) retries: u32,
    pub(crate) last_error: Option<String>,
}
```
