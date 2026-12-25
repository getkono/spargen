# spargen

A compile-time-correct Rust client generator for OpenAPI 3.1.x and 3.2.x. Nothing older.

> **Alpha, with a promise:** if it compiles, it should be correct. If it isn't,
> [open an issue](https://github.com/getkono/spargen/issues); I review them promptly.

- **Typed end to end.** One `async` method per operation, with typed parameters, bodies and errors.
- **No silent gaps.** Every spec construct is supported, warned about, or rejected with a diagnostic
  that says where and why. A typed schema is never quietly turned into `serde_json::Value`.
- **Build time only.** No spargen crate enters your runtime dependency tree.

## Usage

Commit your OpenAPI document, then generate the client from `build.rs`, with `spargen` in
`[build-dependencies]`:

```rust
// build.rs
fn main() {
    let out_dir = std::env::var("OUT_DIR").unwrap();
    spargen::generate(&spargen::Spec::new("api/openapi.yaml").build(format!("{out_dir}/api.rs")))
        .expect_success();
}
```

```rust
// src/lib.rs
mod api {
    include!(concat!(env!("OUT_DIR"), "/api.rs"));
}
```

Or skip `build.rs` and use the [`spargen-macro`](spargen-macro) crate:

```rust
mod api {
    spargen_macro::generate_api!("api/openapi.yaml");
}
```

Then call it:

```rust
let client = api::Client::new("https://api.example.com")?;
let pet = client.get_pet("1").await?.into_inner();
```

[Getting Started](docs/book/src/getting-started.md) walks through the rest, and
[`examples/`](examples) holds complete projects.

## Used in

Two applications, both by spargen's author, use it for their API clients. They are where its
ergonomics get tested:

- **[Capsule](https://github.com/Capsulsaurus/Capsule)**, an end-to-end encrypted photo library.
  Its server's OpenAPI 3.2 document generates the client in the SDK behind its Apple and Android
  apps, and a second, smaller client for the web.
  > Every request to a server is a generated operation
  >
  > — [`capsule-sdk`](https://github.com/Capsulsaurus/Capsule/blob/master/capsule-sdk/README.md)
- **[Beam](https://github.com/justin13888/Beam)**, a media server. The generated client sits in the
  Rust core its native apps share, with open enums and unions so that an installed app keeps working
  when a newer server adds a value.
  > The REST client is never hand-written.
  >
  > — [`beam-client-core`](https://github.com/justin13888/Beam/blob/master/beam-client-core/src/lib.rs)

## Why

<!-- ANCHOR: why -->
Much of the Rust server ecosystem (utoipa, aide) emits OpenAPI **3.1**, while client generators
mostly target 3.0. The two are not interchangeable: 3.1 replaced OpenAPI's own schema dialect with
JSON Schema 2020-12, changing how nullability, bounds, tuples and constants are written. Editing
`openapi: 3.1.0` down to `3.0.0` before generating works only by accident, and silently miscompiles
any schema that uses 3.1 semantics.

Spargen reads 3.1 and 3.2 natively and fails loudly on what it does not support. A 3.0.x document is
rejected with a diagnostic, never converted.
<!-- ANCHOR_END: why -->

## Documentation

- [The book](docs/book/src/SUMMARY.md): the generated API, the runtime, and the CLI.
- [Support matrix](docs/support-matrix.md): what is supported, warned about, or rejected.
- [Diagnostics](docs/errors.md): every code; `spargen explain <code>` gives the details.
- [Contributing](CONTRIBUTING.md).

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.
