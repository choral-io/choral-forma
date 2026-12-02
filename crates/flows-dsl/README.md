# Flows DSL

Forma's `flows-dsl` crate is the reference implementation for parsing and validating Choral Flow Definitions. Its host-independent execution APIs support a bounded slice of the language. Hosts supply authored source and exact JSON text to run pure graphs to completion or replay an execution from durable facts.

```rust
use flows_dsl::{run_definition, validate_definition};

let source = r#"
dsl: choral/flows-v1-beta.2
definition:
  id: deliver
  steps:
    - id: entry
      input: {}
      output: {bind: {$ref: "$input#"}}
"#;
let preview_json = validate_definition(source)?;
let delivery_json = run_definition(source, "1.0000000000000001")?;
assert_eq!(delivery_json, "1.0000000000000001");
# Ok::<(), flows_dsl::DefinitionError>(())
```

The preview includes `kind` (`definition` or `schemas`), `profile`, and `version`. A Definition preview also includes `id`, `entry`, `delivery`, and dependency-ordered steps. Each step has an `id` and a list of `needs` with `alias`, `from`, and `require`. Errors expose `stage()` and `code()` and format as `stage:code` without echoing source or input data. Preserve the returned delivery JSON as text through host handoff and storage.

The Cargo version describes the library interface. The Definition profile `choral/flows-v1-beta.2` identifies the document semantics, while preview `version` identifies the preview JSON shape. These versions evolve independently. The [specification](contract/SPEC.md) and [Definition Schema](contract/definition.schema.json) document the current profile. During preview, the library accepts only its current DSL profile. Version compatibility will be considered from the first stable release.

## Definition validation profiles

A host can apply additional Draft 2020-12 JSON Schemas to the whole Definition document. Each Schema receives the same parsed document, including its root metadata and step list. The base grammar and execution rules always apply. An empty Schema array gives the ordinary Beta.2 behavior.

`ValidationProfile::new(rules, resources)` takes two source texts. Pass the rules as one ordered array and the offline resources as one object keyed by URI. Each argument can independently use JSON or the same single-document YAML subset as a Definition.

The [diagram editor rule](examples/validation-profile/diagram-editor.schema.json) follows `definition.steps` and checks two optional metadata properties on each top-level step. A position has numeric `x` and `y` coordinates, and `collapsed` takes a Boolean. The qualified names are ordinary JSON property names chosen by the editor. This rule works with an empty catalog (`{}`).

The [application rule](examples/validation-profile/application.schema.json) checks a relationship across locations. When document metadata declares an application diagram, each top-level Watcher must specify a nonblank review role string. The [offline catalog](examples/validation-profile/resources.json) supplies its referenced Schema. The following example enables both rules. To run it in another Rust crate, copy the three linked JSON files and the [sample Definition](examples/input-contracts.json) under the same `examples/` paths.

```rust
use flows_dsl::ValidationProfile;
use serde_json::{Value, json};

let diagram = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/validation-profile/diagram-editor.schema.json"));
let application = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/validation-profile/application.schema.json"));
let resources = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/validation-profile/resources.json"));
let profile = ValidationProfile::new(&format!("[{diagram},{application}]"), resources)?;

let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/input-contracts.json"));
let mut document: Value = serde_json::from_str(source)?;
document["metadata"] = json!({"diagram.example.org/type": "application"});
document["definition"]["steps"][0]["metadata"] = json!({
    "diagram.example.org/position": {"x":120, "y":80},
    "diagram.example.org/collapsed": false
});
assert!(profile.validate_execution(&document.to_string()).is_err());
document["definition"]["steps"][1]["metadata"] = json!({"review.example.org/allowed-roles": "reviewer"});
let inventory = profile.validate_execution(&document.to_string())?;
let editor_schema = profile.authoring_schema();
# Ok::<(), Box<dyn std::error::Error>>(())
```

For YAML, write the whole sequence in one file, as in the [amount rules](examples/validation-profile/amount-rules.yaml). The matching [resource catalog](examples/validation-profile/amount-resources.yaml) gives `metadata.amount` an exact decimal upper bound and allows null. Quote local references such as `'#/$defs/amount'`, since an unquoted `#` here starts a comment. Quote the type name `'null'` when a Schema expects the string.

```rust
use flows_dsl::ValidationProfile;

let rules = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/validation-profile/amount-rules.yaml"));
let resources = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/validation-profile/amount-resources.yaml"));
let profile = ValidationProfile::new(rules, resources)?;
# Ok::<(), flows_dsl::ProfileError>(())
```

Pass the exported JSON to a Draft 2020-12 editor or validator with the standard meta-schemas available offline. The crate includes the base grammar automatically. Supply only the rules the host selects and any resources they reference. Two rules can constrain the same property. A rule that closes an object can also reject properties accepted by a different rule. Run `cargo test --locked -p flows-dsl --test validation_profile` from the workspace root to exercise the examples.

For precision-sensitive rules, pass the original Schema, catalog and Definition text to the crate for final admission. JavaScript's `JSON.parse` rounds both `1.0000000000000001` and `1.00000000000000011` to the same `Number`. An editor using those rounded values can accept the second value under a `maximum` of the first. The crate compares the original decimals exactly. Reserializing an already-rounded value cannot recover the lost digits.

An anonymous profile Schema can use local fragments such as `#/$defs/rule` or absolute resource URIs. Give the Schema an absolute `$id` to use relative references such as `role-list.schema.json` in the application example. Catalog keys are absolute, fragment-free URIs. A catalog Schema that declares its own `$id` must resolve to its key. Use Draft 2020-12's default annotation behavior for `format` to match the crate. Unknown keywords in a Schema do not introduce assertions.

For dependencies between properties, use `dependentRequired` for a list of property names and `dependentSchemas` for a Schema. Draft 2020-12 validators differ in their treatment of the legacy `dependencies` keyword.

If your editor uses Ajv 8.20.0, two independent recursive rules with the same `$dynamicAnchor` name can give an order-dependent result. For example, if both recurse through `$dynamicRef: "#node"` and only the second forbids a nested property, Ajv can accept a document containing that property. This also occurs with a hand-written `allOf`. For preview, give unrelated recursions distinct anchor names or validate each rule separately against the document with its offline resources. Use the crate's configured profile for final admission. Ajv 8.20.0 also limits `$dynamicRef` to local fragment references.

Each configuration argument allows up to 256 KiB of source, 32 levels below the root and 8,192 values and object keys counted together. Definitions, rules and catalogs accept one leading UTF-8 byte order mark (BOM), which counts toward the source size. Inside YAML content, U+FEFF is allowed in quoted strings. Keys must be unique strings. The YAML reader rejects anchors, aliases, explicit tags and merge keys. The exported Schema is JSON and fits within 1 MiB, including the base grammar. Execution inputs, call results, submissions and journals still take JSON text.

Editors can register each complete export under a distinct root URI in the same offline registry. The complete export already contains its resources. The exporter derives identifiers for the base grammar and anonymous rules from their contents under `urn:choral:flows-dsl:bundle:`. Give each explicitly named resource a unique URI within a profile. When two profiles share an author-supplied `$id` or catalog URI, use it for the same Schema in both.

`validate_definition` returns the core Definition preview for the supported pure subset and schema documents. `validate_execution` returns the core inventory for supported executable graphs, including calls and Watchers. Both methods also apply the selected Schemas. `ProfileError::Violation` identifies the first failing input Schema by its zero-based index, the offending location in the workflow, and the failed assertion. `ProfileError::Configuration` points into the supplied Schema array or resource catalog.

## Examples and acceptance cases

The [Boolean handoff](examples/boolean-handoff.yaml) delivers the JSON Boolean `false` for `{"approved":false}`. The [three-step memo handoff](examples/memo-handoff.yaml) shows how an intermediate step explicitly carries a memo to the final step.

```rust
let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/memo-handoff.yaml"));
let delivery = flows_dsl::run_definition(source, r#"{"decision":false,"memo":"Sample memo"}"#)?;
assert_eq!(delivery, r#""Sample memo""#);
# Ok::<(), flows_dsl::DefinitionError>(())
```

- [S02.1 · Explicit handoff](tests/fixtures/explicit-handoff-cases.json) checks that forwarding only the decision delivers `false` and that a direct read of an undeclared upstream value fails Definition validation.
- [S02.2 · Value presence](tests/fixtures/value-presence-cases.json) checks that `false`, `null`, and `[]` are delivered as supplied and that a missing field fails binding.

Both Beta.2 acceptance cases use synthetic data. The integration tests also use the [handoff and replay vectors](tests/fixtures/handoff-and-replay-cases.json) and the [numeric binding vectors](tests/fixtures/numeric-binding-cases.json).

## Pure execution

- One inferred entry and one terminal delivery, connected by ordinary steps.
- YAML and JSON Definition source with unique string keys. Inputs are JSON.
- Local named Schema resources, property and item projection, and the business Schema keywords `const`, `enum`, `minLength`, `type`, `properties`, `required`, `items`, `additionalProperties`, `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, `title`, and `description`. A sole `$ref` can refer to an in-document resource.
- JSON Pointer bindings and CEL expressions with JSON scalar results.
- Bounded source, data, expressions, and CEL comprehension iteration. Hosts should run untrusted evaluations in a terminable worker with an outer deadline and memory limits.

The grammar covers the full beta document shape. The pure entry points accept ordinary binding steps. Schema retrieval is disabled.

## Replayable calls and reviews

`validate_execution(source)` returns a JSON inventory of the entry, potential delivery steps, all call positions and targets, and local submission positions. Resolve every listed target before starting an instance. `replay_execution(source, revision, instance, input_json, journal_json)` returns the current execution state as JSON. Both functions take strings and return `Result<String, DefinitionError>`.

The host stores the immutable Definition revision and source, a unique instance ID, the exact entry input and the ordered version-1 journal. Supply the same values on recovery. Start with `{"version":1,"facts":[]}`. The projection is derived. The [review Definition](examples/review-handoff.yaml) and [ordered synthetic journal](tests/fixtures/review-journal.json) exercise registration, one addressed review, a formal Handoff, and required receipt registration.

```rust
let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/review-handoff.yaml"));
let journal = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/review-journal.json"));
let input = r#"{"matterId":"M-42","initialHandoffId":"H-0","amount":1.0000000000000001}"#;
let projection = flows_dsl::replay_execution(source, "review-v1", "sample-42", input, journal)?;
let result: serde_json::Value = serde_json::from_str(&projection).unwrap();
assert_eq!(result["succeededProcesses"], serde_json::json!(["handoff"]));
assert_eq!(result["status"], "completed");
assert_eq!(result["deliveryJson"], r#"{"amount":1.0000000000000001,"matterId":"M-42","predecessor":"H-0","receipt":"R-1"}"#);
# Ok::<(), flows_dsl::DefinitionError>(())
```

Run `cargo test --locked -p flows-dsl --test execution` from the workspace root to exercise every journal prefix, duplicate admissions and failure controls.

### Reading the executable topology

`execution_topology(source: &str) -> Result<String, DefinitionError>` returns a static graph as JSON. It uses the same Definition compiler and diagnostics as `validate_execution`. A host can draw the graph before starting an instance. The [expected graphs](tests/fixtures/execution-topologies.json) cover the review and publication examples.

Version 1 includes `version`, `profile`, the Definition `id`, its `entry` step ID, and `steps` in dependency order with ties broken by step ID. The `deliveryCandidates` array lists possible formal deliveries in that order and is empty for completion-only Definitions.

- Each top-level step has its DSL `id`, a `kind` (`process`, `call` or `watch`), and a `needs` array. A call also gives its procedure `target`.
- A dependency carries its own `alias`, the source step ID in `from`, and `require` (`success` or `output`). An exit filter adds `exit` as an array of names, including for a single name. Omission allows any exit.
- A Watcher's `observe` array contains the direct observation first (`alias`, `from`) and the addressed local submission second (`alias`, `position`, `needs`). For example, the review observes the output of `register` and separately gates `review/submission` on that call's success. The gate belongs to the submission. The Watcher's top-level `needs` is empty.
- Each Watcher case gives its local observation alias in `on` and the declared `exit`, in case evaluation order. Branch predicates and bindings stay in the Definition source. Use replay to determine which exit an instance actually selected.

### Reading and checking external inputs

Use the fixed Definition source and a position from the inventory. The entry takes its step ID (for example `register`), and an externally supplied Watcher input takes its submission position (for example `review/submission`). Other positions return `execution:position`. Both functions check the full executable Definition first.

- `execution_input_schema(source: &str, position: &str) -> Result<String, DefinitionError>` returns standalone Draft 2020-12 JSON Schema text. Objects include the dialect URI. Local named references point into the returned document's `$defs`, which contains only the named resources reachable from this input. Follow the returned references when rendering a form. A missing Schema returns `true`. Explicit Boolean Schemas return `true` or `false`.
- `validate_execution_input(source: &str, position: &str, input_json: &str) -> Result<(), DefinitionError>` checks exact JSON text, the core's input budgets and the position's Schema. Pass the original text to preserve numeric precision. Success returns `()`. A rejected value returns the existing input diagnostic, such as `input:contract` or `input:number_range`.

These operations require only the Definition and run without an instance, a journal or procedure calls. The host checks actor permissions. Replay determines whether the addressed Watcher can accept a submission at that point in the instance. Static validation covers the supplied input. Later bindings and outputs have their own checks.

The [input contract example](examples/input-contracts.json) gives registration and review different contracts with a shared exact decimal bound.

```rust
use flows_dsl::{execution_input_schema, validate_execution_input};

let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/input-contracts.json"));
let position = "review/submission";
let schema = execution_input_schema(source, position)?;
assert!(schema.contains("1.0000000000000001"));
validate_execution_input(source, position, r#"{"amount":1.0000000000000002}"#)?;
# Ok::<(), flows_dsl::DefinitionError>(())
```

### Watcher exit routing

An ordinary step can require a Watcher's success or output on one named exit or a nonempty list of distinct exits. The step waits for the Watcher to release. A match enables the step once its other prerequisites are ready. A mismatch excludes that step and its downstream dependents, including their bindings and calls.

The [publication Definition](examples/knowledge-publication-exits.yaml) and [two synthetic journals](tests/fixtures/publication-journals.json) use one addressed receipt. On `applied`, the execution waits for the index request to return and delivers the identifiers in the reply. On `closed`, it immediately delivers the closure record with its nullable identifiers. Replaying either journal reproduces that result. Run `cargo test --locked -p flows-dsl --test publication` for both paths.

| Possible delivery positions | Fields in the validation inventory                                                        |
| --------------------------- | ----------------------------------------------------------------------------------------- |
| None                        | `delivery: null`                                                                          |
| One                         | `delivery` contains the step ID                                                           |
| Several mutually exclusive  | `delivery: null` and `deliveryCandidates` lists the possible step IDs in dependency order |

Each run still has a single `deliveryJson` field when a value has been produced. For a value-producing Definition, validation checks that every declared exit reaches exactly one ordinary delivery step. Completion-only Definitions may have zero value-producing terminals throughout.

### Host protocol

Each fact has an `address` with `revision`, `instance`, and `position`, plus an `event` object. A top-level call uses its step ID as its position. A review uses `watcherId/localId`. In this slice each top-level step occurs once per instance.

| Event kind         | Additional fields   | Host evidence and result                                                                                                                                       |
| ------------------ | ------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `dispatch`         |                     | Reserve a ready occurrence durably before invoking its returned target with its exact `inputJson`. Recovery shows `awaitingOutcome`.                           |
| `returned`         | `payloadJson`       | A reply from that invocation. Apply ordinary output binding and validation. An invalid return records a technical failure.                                     |
| `returnTooLarge`   |                     | The adapter received a reply whose UTF-8 JSON text exceeds 256 KiB. Record an ordinary `output:size` failure with this bounded receipt.                        |
| `confirmedFailure` |                     | The capability establishes a definite technical failure after invocation. An explicit `onFailure: tolerate` settles only that call, with no output or success. |
| `unknown`          |                     | The call may have taken effect. Record a failed execution with `execution:unknown_outcome`. The adapter owns reconciliation.                                   |
| `submission`       | `id`, `payloadJson` | One authorized submission to an accepting local step. Its input must pass the local Schema.                                                                    |

Check `calls[].state` before dispatch. Only the worker that newly reserves a `ready` call may initiate it. A crash between reservation and the external effect requires adapter evidence to resolve. Replaying a reservation, or receiving the same projection twice, grants no new attempt. The core performs no I/O.

Serialize admissions per instance, for example with a transaction that compares the expected journal revision, checks the candidate prefix, and atomically persists the accepted fact and derived changes. A rejected fact returns `Err` and leaves the previous prefix valid. A projection with `status: "failed"` is an accepted execution outcome and belongs in the history. The host owns authentication, durable inbox/outbox records, concurrency, and delivering each formal output once.

A submission ID identifies one fact at its original address. Equal JSON values for a known identity replay idempotently, including after closure. Changed content conflicts. Two distinct IDs with equal content each contribute one result while the wait accepts input. An invalid, early, or newly arriving late submission is rejected. Call outcomes are immutable per call address. Repeat malformed return text verbatim to replay that outcome.

Every projection contains `status`, `calls`, `waits`, `exits`, `tolerated`, and `succeededProcesses`. Waits include admission readiness and adopted count. Exits identify the chosen Watcher exits, and `tolerated` lists the addresses of tolerated call failures. A failed execution includes `failure` with the position and error. `deliveryJson` appears when the selected ordinary terminal output becomes available, including the string `"null"` for an actual JSON null. It remains visible if required work later fails. Only `status: "completed"` establishes successful completion. A closed or failed instance cannot admit new work. Preserve all fields ending in `Json` as text throughout host storage.

`succeededProcesses` lists each successful top-level `kind: "process"` step ID once, in the order returned by `execution_topology`. Beta.2 requires each Process to declare `output.bind`. Success counts even if its value is `null` or no formal delivery is available yet. Its ID remains visible after a later step fails. An empty array means the prefix establishes no Process successes. In the review example, the array becomes `["handoff"]` as soon as the review submission is accepted, while receipt registration is still pending.

### Replay slice and bounds

- One inferred entry and at most one formal delivery on each successful path. Exit filters on ordinary steps may refer to one routing Watcher per Definition. Other prerequisites can use ordinary success or output dependencies. A completion-only call may be a separate required terminal. Calls support authored arguments, result bindings, output Schemas and the confirmed-failure policy.
- A Watcher directly observes one upstream output and accepts one kind of addressed local submission after that same source succeeds. The evaluator adopts the upstream output before exposing the local step for admission. The local step has an externally supplied input and a pure output binding. Every case uses `on` with the local ID and a case-local output. Evaluate cases in authored order on each fresh submission and freeze the selected exit and output together. A terminal Watcher requires an ordinary processing handoff.
- Each submitted fact forms its own batch. Multi-source races and simultaneous batches, timers, observing a conditionally excluded upstream step from another Watcher, imports, context, child invocations, loops, predicate calls and cancellation are outside this interface. Full two-stage orchestration and cross-host recovery require separate verification.
- Version 1 accepts JSON objects for the journal, facts, addresses and events. The complete wire document fits within 4 MiB and 256 facts. A dispatch reserves a fact slot and space for an escaped 256 KiB return. Later appends preserve those reservations. On `execution:journal_capacity` the host keeps the previous prefix and performs no new effect. Compact the JSON envelope for storage and retain the original payload text. Keep duplicate deliveries out of the stored journal once verified.
- The core checks capacity on each append. A long-lived wait or a long sequence of calls can exhaust the journal before another action is admitted. Revision, instance and submission IDs are nonempty and at most 256 UTF-8 bytes. Workers should bound evaluation time and memory.
