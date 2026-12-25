# Compatibility Omit Mode

By default, one unsupported construct rejects the whole document. When you don't control the spec,
you can generate a client for part of it:

- **Omit** what you don't want, by name or glob.
- **Keep** only the operations you do want.
- **Auto-carve** whatever spargen cannot represent.

None of these changes the file on disk, and each removed construct is reported as `W009`.

```rust
let spec = spargen::Spec::new("api/openapi.yaml").add_omit(spargen::omit! {
    paths { "/admin/**"; }
    operations { post "/repos/{owner}/{repo}/releases/{release_id}/assets"; }
    components {
        schemas { "Legacy*"; }
        request_bodies { "legacy-body"; }
    }
    pointers { "/paths/~1legacy/get/responses/200"; }
    file("schemas/legacy.yaml") {
        pointers { "/properties/unsupported"; }
    }
});
```

- Every rule must match something, or generation fails with `E019`. A stale rule never goes unnoticed.
- A `$ref` to an omitted component is an error. Omit what uses it too, or use auto-carve.
- If what remains is not a valid document, generation fails with `E020`.
- The generated file's provenance includes a fingerprint of the rules.

Prefer explicit, reviewed rules in committed code, and use auto-carve to get started.

## Globbing (bulk omits)

A path, component name or pointer that contains a metacharacter removes everything it matches:

| Token | Matches |
| --- | --- |
| `*` | any characters within one segment |
| `**` | any characters, across `/` |
| `?` | one character other than `/` |
| `\*`, `\?`, `\\` | that character, literally |

## Keep rules (allow-list)

To use a few operations of a large API, name those instead:

```rust
use spargen::OmitMethod;

let spec = spargen::Spec::new("api/openapi.yaml")
    .add_keep_operation(OmitMethod::Get, "/v1/sync")
    .add_keep_operation(OmitMethod::Get, "/v1/blob/{address}");
```

Once there is a keep rule, spargen omits every other operation, all webhooks, and every component
that nothing left in the document reaches.

- Paths are exact or globs, as in omit rules. A rule that matches no operation is `E019`.
- Keep rules are matched against the original document; omit rules then apply on top.
- A path entry that is a `$ref` is kept whole if any of its operations is kept.
- An `additionalOperations` method cannot be named by a keep rule, so it is omitted.
- `Spec::add_omit` appends a profile's keep rules too, and `Spec::clear_omissions` removes both kinds.

In `spargen.toml`, use a `[[keep]]` entry with `method` and `path`. On the command line, use
`--keep-operation "get /v1/sync"`; in the macro, `keep { get "/v1/sync"; }`.

## Auto-carve

`Spec::with_carve(Carve::Auto)`, `carve = true`, `--carve`, or the macro's `carve` removes the
smallest operation, path or component around each rejected construct. It repeats until the rest
generates, since removing one construct can leave a `$ref` to it dangling.

- Constructs in referenced files are carved where they are, or at the `$ref`s that reach them.
- If a rejection has nothing removable around it, spargen reports it and writes no output.
- The same spec always carves the same constructs.

## `spargen.toml` and the analysis CLI

Put rules in `spargen.toml` beside the spec when the build and the CLI must agree on them. The CLI
and `generate_api!` read that file automatically; `build.rs` opts in:

```rust
let spec = spargen::Spec::new("api/openapi.yaml")
    .discover_config_file()?
    .with_carve(spargen::Carve::Off);   // a setter called later wins over the file
```

The keys present decide what kind of rule an entry is, and a key that doesn't belong is an error:

```toml
[[omit]]
path = "/admin/**"                      # a path

[[omit]]
method = "get"                          # an operation
path = "/pets"

[[omit]]
component = "schemas"                   # a component: schemas, responses, parameters, request_bodies,
name = "LegacyPet"                      # headers, security_schemes, path_items, or media_types

[[omit]]
pointer = "/components/schemas/X"       # a JSON Pointer
file = "extra.yaml"                     # optional; default is the root document
```

The equivalent flags, which add to the file's rules:

```bash
spargen check spec.yaml \
  --omit-path "/pets/{id}" \
  --omit-operation "get /pets" \
  --omit-component "schemas:LegacyPet" \
  --omit-pointer "extra.yaml#/components/schemas/X"   # or "/pointer" for the root document
```

A rule's `file` is relative to the root document's directory. Fewer trailing
path components work if only one loaded file ends in them; if several do, the rule is `E019`.

The [CLI reference](https://github.com/getkono/spargen/blob/master/docs/book/src/cli.md#spargentoml-reference)
lists the other keys and how flags combine with the file.
