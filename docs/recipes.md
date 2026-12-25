# Framework round-trip recipes

Many Rust web frameworks generate an OpenAPI document from server code. Spargen turns that document
back into a typed client:

```text
Rust server  →  framework  →  OpenAPI document  →  spargen  →  typed Rust client
```

| Framework | Emits | Works directly? |
| --- | --- | --- |
| [utoipa](#utoipa) 5.x | 3.1.0 | Yes |
| [aide](#aide) | 3.1.0 | Yes |
| [poem-openapi](#poem-openapi) | 3.0.0 | No, upgrade the document to 3.1 first |

A sample document for each is in
[`corpus/recipes/`](https://github.com/getkono/spargen/blob/master/corpus/recipes/README.md), and
`spargen/tests/recipes.rs` checks the outcomes described here.

## Wiring the generate step (applies to all frameworks)

Export the document, commit it as `openapi.json`, and generate from `build.rs`:

```rust
// build.rs
fn main() {
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let build = spargen::Spec::new("openapi.json").build(format!("{out_dir}/api.rs"));
    spargen::generate(&build).expect_success();
}
```

In CI, `spargen check openapi.json` reports the same problems without generating code.

## utoipa

[utoipa](https://github.com/juhaku/utoipa) derives the document from `#[derive(ToSchema)]` models and
`#[utoipa::path(...)]` handlers.

```rust
use utoipa::OpenApi;

let json = ApiDoc::openapi().to_pretty_json().expect("serialize openapi");
std::fs::write("openapi.json", json).unwrap();
```

| utoipa | In the document | Generated |
| --- | --- | --- |
| `Option<String>` | `type: ["string", "null"]` | `Option<String>` |
| `Option<Category>` | `oneOf: [{ "type": "null" }, { "$ref": … }]` | `Option<Category>` |
| Flattened or composed model | `allOf` | One merged struct |
| `#[serde(tag = "…")]` enum | `oneOf` + `discriminator` | An enum dispatched by tag |
| `200` and `404` bodies | Two responses | The success type, and a typed error (`GetPetError`) |
| `SecurityScheme::Http` bearer | `http` / `bearer` | A bearer credential setter |

Some 3.0-era validators flag `{"type": "null"}`. It is valid OpenAPI 3.1.

## aide

[aide](https://github.com/tamasfe/aide) documents an axum app, with schemas from
[schemars](https://graham.cool/schemars/).

```rust
use aide::axum::ApiRouter;
use aide::openapi::OpenApi;

let mut api = OpenApi::default();
let router = ApiRouter::new()
    .api_route("/items", aide::axum::routing::get(list_items))
    .finish_api(&mut api); // populates `api`

std::fs::write("openapi.json", serde_json::to_string_pretty(&api).unwrap()).unwrap();
```

| aide / schemars | In the document | Generated |
| --- | --- | --- |
| `Option<String>` | `anyOf: [{ "type": "string" }, { "type": "null" }]` | `Option<String>` |
| `Option<i32>` | `type: ["integer", "null"]` | `Option<i32>` |
| Externally tagged enum | `oneOf` of closed objects with distinct required keys | An enum dispatched by content |
| Untagged scalar enum | `oneOf: [{ "type": "string" }, { "type": "integer" }]` | An enum dispatched by JSON type |
| `#[serde(flatten)]` | `allOf` | One merged struct |
| `200` and `400` bodies | Two responses | The success type, and a typed error (`GetItemError`) |

Expect `W001` for keywords such as `minimum` and `pattern`: the generated types don't enforce them.

## poem-openapi

[poem-openapi](https://github.com/poem-web/poem) emits OpenAPI 3.0.0, which spargen rejects with
[`E001`](errors.md) because 3.0 describes schemas differently.

```rust
use poem_openapi::OpenApiService;

let service = OpenApiService::new(Api, "My API", "1.0");
std::fs::write("openapi.json", service.spec()).unwrap();
```

Convert the exported file to 3.1 with a 3.0-to-3.1 upgrade tool, or by hand if it is simple:

1. Set `openapi` to `"3.1.0"`.
2. Replace `nullable: true` on a schema of type `T` with `type: ["T", "null"]`.
3. For a nullable `$ref`, use `oneOf: [{ "type": "null" }, { "$ref": … }]`.

## Carving unsupported idioms

One construct spargen cannot represent, such as `$dynamicRef` ([`E006`](errors.md)), rejects the whole
document. Auto-carve drops only that part, reports it as `W009`, and generates the rest:

```rust
let build = spargen::Spec::new("openapi.json")
    .with_carve(spargen::Carve::Auto)
    .build(format!("{out_dir}/api.rs"));
```

`spargen check --carve` shows what would be dropped. To choose what to remove yourself, see
[compatibility omit mode](compatibility.md).
