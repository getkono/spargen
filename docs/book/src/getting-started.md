# Getting Started

Commit your OpenAPI document and any files it references, then generate the client in one of two ways:

- **`build.rs`**: add `spargen` to `[build-dependencies]` and include the generated file.
- **Macro**: add `spargen-macro` to `[dependencies]` and call `generate_api!`.

Both produce the same client, and neither adds a spargen crate to your runtime dependencies. For a
complete project, see
[`examples/petstore`](https://github.com/getkono/spargen/tree/master/examples/petstore).

## Generate a client

### `build.rs` mode

```rust
// build.rs
fn main() {
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let build = spargen::Spec::new("api/openapi.yaml").build(format!("{out_dir}/api.rs"));
    spargen::generate(&build).expect_success();
}
```

```rust
// src/lib.rs
mod api {
    include!(concat!(env!("OUT_DIR"), "/api.rs"));
}
```

- The client regenerates when the spec, a referenced file, the lock file or the configuration changes.
- To commit the generated client, use `"src/api.rs"` as the output.
- The include site needs no lint attributes, and the module may be `pub`.

### Macro mode

```rust
mod api {
    spargen_macro::generate_api!(spec = "api/openapi.yaml");
}
```

The path is relative to your `Cargo.toml`. The
[`spargen-macro` README](https://github.com/getkono/spargen/tree/master/spargen-macro) lists every
argument. The macro cannot show warnings, so run `spargen check` to see them.

### Configuration

Set options on `Spec`, or in a [`spargen.toml`](./cli.md#spargentoml-reference) beside the spec. The
macro and the CLI read that file automatically; `build.rs` opts in with
`Spec::discover_config_file()`. Setters called after it win.

`generate` returns a `Report` with `diagnostics()` and `outcome()`. If `truncated()` is true, the run
stopped at `batch_cap` and there may be more problems than it lists.

## Runtime dependency contract

The generated code uses crates that you declare yourself. Print the exact block for your spec:

```bash
cargo install spargen --features cli
spargen deps api/openapi.yaml
```

Spargen checks your `Cargo.toml` against that list at build time and fails with `E023` if something is
missing or out of range:

- Higher compatible versions, extra features and unrelated dependencies are fine.
- `reqwest` must have its default features off.
- In a `publish = false` package, the version in `Cargo.lock` is checked instead of the requirement.

### Workspace inheritance and the full contract

`workspace = true` dependencies are followed to `[workspace.dependencies]`. Turn `reqwest`'s default
features off there: a member's own `default-features = false` does not count, because Cargo versions
disagree about it.

`spargen explain E023` prints the full contract.

### Cargo integration

Rebuild triggers and the dependency check need a build script. `Build::with_cargo` decides what
happens elsewhere, such as in a test or a script:

| Value | In a build script | Elsewhere |
| --- | --- | --- |
| `Auto` (default) | Both run | `W013`; neither runs |
| `Required` | Both run | `E024`; generation fails |
| `Off` | Neither runs | Neither runs |

`W012` means a build script ran but its manifest could not be found, so only the check was skipped.

## The generated client API

Every spec produces the same shape of client:

```rust
use api::{types, Client};
use secrecy::SecretString;

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let client = Client::new("https://api.example.com")?
    .with_bearer_auth(SecretString::from("token"));

// Path parameters are positional; the rest go in a per-operation `…Params` struct.
let pets = client
    .list_pets(api::ListPetsParams { limit: Some(20), ..Default::default() })
    .await?;
let pets: Vec<types::Pet> = pets.into_inner();

let pet = client.get_pet("1").await?.into_inner();
assert_eq!(pet.status, types::Status::Available);
# Ok(())
# }
```

- Each method returns `Result<ResponseValue<T>, Error<E>>`. `into_inner()` gives the body, and
  `into_parts()` also gives the status and headers.
- Build a model from its required fields, then set optional ones:
  `types::Pet::from(types::PetRequired { id, name }).with_tag("dog")`.
- `Error<E>` is the same enum for every operation, and implements `std::error::Error`.

[Generated API & Guarantees](./generated-api.md) describes all of it.

## Next steps

- [Runtime & Ergonomics](./runtime.md): timeouts, retry, streaming, blocking and wasm.
- [CLI Reference](./cli.md): check a spec, or see what a new version of it would break.
- [Framework Recipes](./recipes.md): clients for utoipa, aide and poem-openapi servers.
- [Feature Support](./support-matrix.md): exactly what is handled.
