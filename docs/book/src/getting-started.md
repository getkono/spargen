# Getting Started

This walkthrough installs spargen, generates a client from a spec, and shows the shape of the
generated API. The complete, runnable version is
[`examples/petstore`](https://github.com/getkono/spargen/tree/master/examples/petstore), which
drives the generated client against a local mock server; its README lists what it exercises.

## Install

Vendor the OpenAPI document and every local `$ref` target in your source tree, then choose one of
two compilation-time paths:

- Add `spargen` under `[build-dependencies]` and call `spargen::generate` from `build.rs`.
- Add `spargen-macro` under `[dependencies]` and invoke `generate_api!` in a Rust module.

Both crates are host/build-time only. The optional [CLI](./cli.md) provides analysis and vendoring
tools; it has no `generate` subcommand.

## Generate a client

`Spec` decides **what** is generated; `Build` adds **where**. Only `generate` writes a file, so
only `generate` takes a `Build`; `check`, `diff`, `requirements`, and `vendor` take a `Spec` and
never ask for an output path they would not use. Both types have private fields and chained
setters, so a new knob is additive rather than breaking.

`Spec`'s knobs are `uuid`, `datetime`, `error_body_cap`, `batch_cap`, `carve`, `open_narrowing`,
`open_unions`, `closed_enums`, `verbatim_docs` and `testing`, each set by its `with_` setter, and the lists
`add_omit`/`add_omit_rule`/`add_keep_operation` and `add_bound_header` append to, read back by
`omissions` and `bound_headers`. They can equally be read from a
[`spargen.toml`](./cli.md#spargentoml-reference) (`Spec::config_file`,
`Spec::discover_config_file`) — the same file the CLI and the macro read, parsed by the library
so the three cannot drift. Setters called afterwards still win, so build code stays
authoritative. `generate` names each applied file as a `cargo:rerun-if-changed` path, so editing
it regenerates the client; a `spargen.toml` created after the last build is picked up only once
the build reruns for another reason, such as touching the spec.

`Report` reads through accessors — `report.diagnostics()`, `report.outcome()`, and
`report.truncated()`. A run that reaches `batch_cap` stops collecting and drops the rest;
`truncated()` is `true` in exactly that case, and the rendered report says so on its last line.
Treat a truncated report as a partial view: fixing everything it lists may not be enough, so raise
`batch_cap` to see the remainder.

### `build.rs` mode

```rust
// build.rs
fn main() {
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let build = spargen::Spec::new("api/openapi.yaml").build(format!("{out_dir}/api.rs"));
    // `Generated` on a cold build, `Cached` on a warm one — `expect_success` accepts both.
    spargen::generate(&build).expect_success();
}
```

`generate` emits Cargo dependency directives for the root schema, every transitive `$ref`, the
lock file, and the output. It keeps a content-addressed cache under `OUT_DIR`, and regenerates if
any input changes or if the output is missing or manually edited. To vendor the generated client,
use `"src/api.rs"` as the output and commit that file; generation still happens during compilation.

The generated file carries no crate-level inner attributes, so it drops straight in:

```rust
mod api {
    include!(concat!(env!("OUT_DIR"), "/api.rs"));
}
```

The include site needs no lint attribute either. Each generated top-level item allows the lints
that judge what the spec chose or where you put the module (`missing_docs`, `unreachable_pub`,
`dead_code`, `clippy::pedantic`, `clippy::nursery`), and the spec's prose is rewritten so rustdoc's
link and HTML lints find nothing in it and none of its code blocks runs as a doctest
(`Spec::with_verbatim_docs(CarriedDocs::Verbatim)` keeps it as written). Either way, a lone CR ends its line, a
bidirectional control (U+202A–U+202E, U+2066–U+2069) is written as its visible `\u{…}` escape, and
a list item's continuation lines sit at its content column, so rustc and Clippy accept every doc
comment. An
`#[expect(…)]` of any of those lints left at an existing include site is now unfulfilled, which
`deny(warnings)` turns into an error: drop it, or the whole attribute.

The module may be public too (`pub mod api { … }`): the embedded runtime stays private inside it,
and no documentation a public item carries links into it, so `RUSTDOCFLAGS="-D warnings" cargo
doc` passes either way.

Your `[dependencies]` provide the runtime set the generated code needs. The
[petstore `Cargo.toml`](https://github.com/getkono/spargen/blob/master/examples/petstore/Cargo.toml)
is a copyable template.

### Runtime dependency contract

`spargen deps <spec>` prints the exact `[dependencies]` block a spec's generated client needs:
each crate's tested caret floor and the features the compiled API uses, from the same table the
audit reads (see the [CLI reference](./cli.md#spargen-deps)). You may choose a higher compatible
floor; spargen rejects a requirement that could resolve below a floor or beyond the next semver
breaking line, and `reqwest` must have its default features off.

A package that sets `publish = false` builds only with the versions its `Cargo.lock` resolves, so
when that lockfile sits at the workspace root the audit checks the locked version of each crate
instead of the requirement: a broad `serde = "1"` inherited from `[workspace.dependencies]` passes
while the lockfile resolves it at or above the floor. A publishable package keeps the requirement
check, because its users resolve the requirement with lockfiles of their own, and so does a
`publish = false` package built as a git or registry dependency from Cargo's source cache, or from
a `cargo vendor` or other directory source (recognised by the `.cargo-checksum.json` beside its
manifest), which the dependent workspace's lockfile resolves. Every version
diagnostic says which of the two it checked, and names the `[workspace.dependencies]` entry to
change when the requirement is inherited. The lockfile is a rebuild trigger beside the manifests.

The audit happens during both `build.rs` and proc-macro expansion and fails compilation with
`E023` before generated output is accepted. Cargo cannot add spec-derived features after it has
resolved dependencies: build scripts and proc macros run later in the compilation. Spargen
therefore checks the manifest, Cargo performs resolution, and rustc provides the final proof that
the selected versions expose every API and trait the generated client uses. Extra application
dependencies and features are allowed.

#### Workspace inheritance and the full contract

A dependency may be declared `workspace = true` and inherited from `[workspace.dependencies]`;
the audit follows it to the workspace root the way Cargo does. The one trap is `reqwest`'s
default features: disable them in `[workspace.dependencies]` itself. A member's
`default-features = false` over a root that leaves them on is ignored by Cargo below edition 2024,
refused on edition 2024 by Cargo before 1.99, and honoured on edition 2024 from Cargo 1.99. The
audit gives one verdict on every Cargo, so it does not count that member `false`: it asks the root
to disable the defaults. The complete contract, including how the
root is found and what the diagnostic reports when it cannot be read, is the text
`spargen explain E023` prints, reproduced here verbatim:

> {{#include ../../../spargen/src/runtime_contract_e023_explain.txt}}

#### Cargo integration

Rebuild triggers and the consumer-manifest dependency audit (`E023`) both need a real
build-script process. `Build::with_cargo` decides what happens when there is not one:

| Value | Under a build script | Anywhere else |
| --- | --- | --- |
| `Auto` (default) | emit directives, run the audit | `W013` — no rebuild triggers, no audit |
| `Required` | emit directives, run the audit | `E024` — generation fails |
| `Off` | nothing, silently | nothing, silently |

A build script is served by `Auto`, the default; `Required` is the stricter opt-in for one where a
missing rebuild trigger would ship a stale client. A test or code-generation script wants `Off`. `W012` covers
the narrower case of a build script whose consuming manifest cannot be located, so the audit is
skipped even though directives were emitted.

### Macro mode

```rust
mod api {
    spargen_macro::generate_api!(spec = "api/openapi.yaml");
}
```

The `spargen.toml` beside the spec is always discovered and applied first; the macro's switches
override it in either direction (`carve` or `carve = true` turns one on, `no_carve` or
`carve = false` turns it off), its caps replace the file's values, and its `omit { ... }` adds
rules to the file's `[[omit]]` rules. A switch, `datetime` or cap given twice, in either spelling,
is a compile error; `omit`, `keep` and `bound_header` may repeat and accumulate. The spec path is
relative to the crate's `Cargo.toml`, while an `omit { file("…") { … } }` path is relative to the
spec's directory, as a `$ref` is. Cargo and rustc track the root schema, every transitive
source file, `spargen.lock`, and the `spargen.toml` it applied through the expansion. The
[`spargen-macro` README](https://github.com/getkono/spargen/tree/master/spargen-macro) gives
every argument the macro accepts.

## The generated client API

Every spec lowers to the same surface, so the shape below is stable across clients:

```rust
use api::{types, Client};
use secrecy::SecretString;

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
// `new` refuses a base URL that is not `http` or `https`; `with_client` sends on a preconfigured reqwest::Client
// (TLS choice, proxies, timeouts); `with_backend` installs a retry or middleware adapter, or a
// transport of your own. `with_base_url` repoints a clone without rebuilding it.
let client = Client::new("https://api.example.com")?
    .with_bearer_auth(SecretString::from("token"));

// One async method per operation. Path parameters are positional; every other parameter lives in
// a per-operation `…Params` struct, which derives `Default` where all of them are optional and
// otherwise converts from its `…ParamsRequired` struct, whose fields are the required ones.
let pets = client
    .list_pets(api::ListPetsParams { limit: Some(20), ..Default::default() })
    .await?;
let pets: Vec<types::Pet> = pets.into_inner(); // ResponseValue<T> → T

// A path parameter is positional; a string one takes `impl Into<String>`. Errors are a closed
// taxonomy of `Error<E>`, and every generated error type is a `std::error::Error` — which is what
// lets the `?` above and here flow into this function's `Box<dyn std::error::Error>`.
let pet = client.get_pet("1").await?.into_inner();
assert_eq!(pet.status, types::Status::Available);
# Ok(())
# }
```

Key points of the surface:

- `Client::new(base_url)` / `Client::with_client(reqwest::Client, base_url)`.
  `client.clone().with_timeout(Some(duration))` derives a client whose calls each fail with
  `Error::Timeout(TimeoutKind::Total)` past that deadline (an `EventStream` operation excepted);
  the runtime guide's [Timeouts](./runtime.md#timeouts) section states every bound.
- One `async` method per operation returning `Result<ResponseValue<T>, Error<E>>`;
  `.into_inner()` unwraps the decoded body, and `.into_parts()` yields the status, headers and
  body, each owned. Required string parameters take `impl Into<String>`, and a `…Params` bundle
  holding only optional parameters takes `impl Into<Option<…>>`, so `None`, `Some(params)`, and
  `params` all compile; one holding a required parameter takes `impl Into<…Params>`, so its
  `…ParamsRequired` struct passes straight in, or the bundle built from it with `From`.
- An object struct with a required member is built from its `<Type>Required` struct, whose
  fields name those members (`types::Pet::from(types::PetRequired { id, name })`), then one
  `with_<member>(value)` per optional member, and compares with `==`; the
  [generated surface](./generated-api.md#generated-surface) states what the conversion sets and
  when a struct has `new()` and implements `Default`.
- `Client::with_bearer_auth(token)`, one typed setter per declared security scheme (here
  `bearerAuth`), registers a static secret (via `secrecy`), and its `_provider` and
  `_refreshable` siblings an async token provider; operation `security` requirements attach
  them, and `without_bearer_auth()` unregisters it. The
  [generated surface](./generated-api.md#generated-surface) states how an
  alternative is selected and how each credential failure is typed.
- `Client::with_bound_header(name, value)?` sets a header every operation declares once on the
  client, where the build bound it with `Spec::add_bound_header("X-Api-Version")`: no operation takes
  an argument for it, and one that requires it fails before anything is sent, as
  `RequestError::MissingBoundParameter`, while no value is bound. A value that is not a valid
  header value is refused when it is bound, as `Error::RequestConstruction`.
- A closed error taxonomy, `Error<E>`, identical across all spargen output; every generated error
  type is a `std::error::Error`. The
  [generated surface](./generated-api.md#generated-surface) lists every variant
  and the accessors over them; [problem details](./runtime.md#problem-details) and the
  [retry adapter](./runtime.md#retry) build on it.
- The [generated surface](./generated-api.md#generated-surface) states how
  spec documentation metadata and `deprecated` reach rustdoc and `#[deprecated]`.

## Next steps

- [Generated API & Guarantees](./generated-api.md) — the full generated surface, the design
  guarantees, and the versioning policy.
- [CLI Reference](./cli.md) — `check`, `deps`, `lock`, `diff`, and `explain`.
- [Runtime & Ergonomics](./runtime.md) — retry, middleware, blocking, wasm, pagination, streaming.
- [Framework Recipes](./recipes.md) — generating from utoipa / aide / poem-openapi output.
- [OpenAPI 3.2 Scope](./openapi-3.2.md) — the focused delta from 3.1 and its disposition.
- [Feature Support](./support-matrix.md) — exactly which 3.1/3.2 constructs are handled.
