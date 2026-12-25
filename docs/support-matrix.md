# Support Matrix

What spargen does with each OpenAPI 3.1.x and 3.2.x construct. There are three outcomes:

- **Supported**: it generates typed code.
- **Warned** (`W###`): generation succeeds, and the report says what has no effect or was narrowed.
- **Rejected** (`E###`): generation fails and writes nothing.

`spargen explain <code>` lists every case that reaches a code. [OpenAPI 3.2 scope](openapi-3.2.md)
covers what is specific to 3.2, and [compatibility omit mode](compatibility.md) shows how to generate
around a rejected construct.

## Document

| Construct | Supported | Warned | Rejected |
| --- | --- | --- | --- |
| Version | `3.1.x` and `3.2.x`, each validated against its official schema | - | Any other version, 3.0.x included (`E001`) |
| Schema dialect | The OAS 3.1 base dialect, plain JSON Schema 2020-12, and, in 3.2 documents, the OAS `2025-09-17` dialect | `discriminator` (`W011`) and `xml` (`W006`) under plain 2020-12, which does not define them | Any other dialect (`E002`) |
| Structure | JSON or YAML that is valid OpenAPI, in every referenced file | - | Malformed or invalid documents, such as a repeated `operationId`; also an internal spargen failure (`E011`). Duplicate keys (`E022`) |
| Servers | A typed builder per templated server; path and operation overrides, with variables at their defaults | Unused server variables, and any override after the first (`W011`) | - |
| Path items | Every method, 3.2's `QUERY` and `additionalOperations` included; `$ref`, one level deep | - | A `$ref` to another `$ref` (`E004`), or a `$ref` beside other operations or parameters (`E016`) |
| Descriptions | `summary`, `description`, `title` and `deprecated` become rustdoc and `#[deprecated]` | `summary` or `description` on a Reference Object (`W011`) | - |
| Webhooks, callbacks, links | - | Acknowledged; no code is generated (`W002`) | - |

## References

| Construct | Supported | Warned | Rejected |
| --- | --- | --- | --- |
| Local and relative-file `$ref` | Components, files, and JSON Pointers into a schema, recursion included | - | A target that cannot be found or followed, and static `$id`/`$anchor` scopes (`E004`) |
| Remote `$ref` | Read offline from the copy that `spargen lock` vendored and hash-pinned | - | Not pinned, or a scheme such as `urn:` (`E003`); changed or missing copy (`E021`); failed fetch (`E025`) |
| Same schema name in the root and a referenced file | The root's declaration wins for `#/components/schemas/<name>`; parameters, bodies, responses, headers and media types are read from the referenced file | The file's own schema is shadowed (`W011`) | - |

References inside constructs never lowered for a client, such as a webhook body, are not checked.

## Schemas

| Construct | Supported | Warned | Rejected |
| --- | --- | --- | --- |
| Objects, arrays, maps, scalars | Typed structs, `Vec`s, maps and scalars. A schema that gives no type is `serde_json::Value` | Validation-only keywords such as `minLength` (`W001`) | Nesting beyond the depth cap (`E014`) |
| Nullability | `null` is allowed only where every constraint at that location allows it. A `type` of only `null` beside an `allOf` that makes a non-null type is read as nullable | OpenAPI 3.0's `nullable`, which is ignored (`W001`) | An `enum`, `const` or `anyOf` that leaves only a `null` the `type` refuses (`E013`) |
| Recursion | Self-, mutual and cross-file cycles, boxed where they close; a nullable one is `Option<Box<T>>` | - | A union that is only itself (`E007`) |
| String `enum`/`const` | A Rust enum with an `Unknown` variant for unlisted values; `closed_enums` removes that variant | - | Values of mixed or non-scalar kinds (`E008`) |
| Integer and boolean `enum`/`const` | A checked newtype with a constant per value | - | Floats, and integers outside the `format`'s range (`E008`) |
| `oneOf`/`anyOf` | A Rust enum, chosen by discriminator, JSON type, or trying each typed variant. `open_unions` adds an `Unknown` variant for unlisted tags | A branch that can never match (`W011`), or branches the generated type cannot tell apart (`W001`) | A union that cannot become one enum, or a 3.2 optional tag with no `defaultMapping` (`E007`) |
| `discriminator` | Tag dispatch, `mapping`, and 3.2 `defaultMapping` | One that selects nothing: no union beside it, or a member no tag names (`W011`) | A mapping to a missing schema (`E004`) |
| `allOf`, and `$ref` with siblings | Merged into one type; a union among them is met branch by branch | `additionalProperties: false` that would forbid another member's properties, read as closing the merged struct (`W011`) | A merge that is empty, unrepresentable, or has two unions to combine with objects (`E013`) |
| Tuples (`prefixItems`) | Fixed-length tuples: closed by `items: false`, `maxItems`, or `unevaluatedItems: false` | - | Tuples with a variable-length rest (`E015`) |
| `patternProperties` | A typed map when every value has the same type | The key pattern is not enforced (`W001`) | Mixed value types (`E005`) |
| Dynamic references | - | - | `$dynamicRef`, `$dynamicAnchor`, `$recursiveRef`, `$recursiveAnchor` (`E006`) |
| `default` | A scalar default is returned by the field's `{field}_or_default()`; it is never filled in or sent | A default with no field to carry it, or of the wrong type (`W005`) | - |
| `readOnly`, `writeOnly` | `readOnly` members are never sent in a request | A `required` one may be absent when decoded (`W015`) | - |
| Binary | `format: binary` is `Bytes` for a whole body or multipart part; `contentEncoding: base64` and `base64url` are typed bytes everywhere | `format: binary` inside JSON, XML or a form, which is a `String`, and any other `contentEncoding` (`W001`) | - |
| Dates | `time` (default), `jiff`, or `String` | The deprecated `chrono` backend (`W017`) | - |

## Media

| Construct | Supported | Warned | Rejected |
| --- | --- | --- | --- |
| JSON | `application/json` and `application/*+json` types | - | - |
| XML | Request bodies and single-body responses, with `xml.name`, `xml.attribute` and `nodeType: attribute` | A hint that is not applied, such as on a schema also used outside XML (`W006`) | A hint that cannot be honored (`E009`); an invalid name, or `nodeType` beside `attribute` or `wrapped` (`E011`) |
| Text | `text/*` with a scalar, binary or untyped schema | - | An object or array (`E009`) |
| Bytes | `application/octet-stream`, CBOR, and `image`, `audio` and `video` types, as raw bytes | - | A structured schema, or an unknown type such as `application/pdf` (`E009`) |
| Forms and multipart | Object requests with Encoding Objects; binary multipart properties are file parts | Encoding fields with no effect (`W011`) | Non-object bodies, response bodies, binary form fields, and undefined encodings (`E009`) |
| Streams | SSE, JSON Lines/NDJSON and JSON Text Sequences with `itemSchema`, as the only success body | `itemSchema` on other media (`W010`) | A stream anywhere else, or as a request (`E009`) |
| Ranges such as `text/*` | On responses, ranked below concrete types | - | As a request body with nothing concrete to send (`E009`) |
| Several types for one body | The best-ranked one, JSON first | The others are not generated (`W014`) | - |
| `contentMediaType`, `contentSchema` | On a 3.2 SSE event's `data`; `contentMediaType` also on an untyped multipart part | Anywhere else (`W001`) | - |

## Parameters

| Construct | Supported | Warned | Rejected |
| --- | --- | --- | --- |
| Styles | Every style the specification defines, with `explode` and `allowReserved` | `allowReserved` where nothing is encoded, and `allowEmptyValue` (`W011`) | Combinations the specification leaves undefined, nested values in `simple` or `form`, and values that cannot be serialized (`E010`) |
| `content` parameters | JSON and `text/*` | - | No schema (`E010`), or another media type (`E009`) |
| `in: querystring` (3.2) | One, as JSON or form-urlencoded | - | A non-object form (`E010`), or one combined with `query` (`E011`) |
| Header parameters | Method arguments, or bound once on the client with `bound_headers` | `Accept`, `Content-Type` and `Authorization`, which the specification ignores (`W011`) | Binding a header that no operation declares (`E026`) |
| Declaration | Path parameters positional, the rest in a `…Params` struct | - | Duplicates, and path templates that do not match (`E011`) |

Path values are always encoded, so a value cannot change the route.

## Responses

| Construct | Supported | Warned | Rejected |
| --- | --- | --- | --- |
| Success and error bodies | One type per side, or an enum when several statuses are documented. An undocumented status is `Error::UnexpectedStatus` | - | A key that is not a status, a range or `default` (`E011`) |
| Bodyless responses | `()` for `HEAD`, `204`, `205`, `304`, and responses without `content` | `content` declared where no body can be sent (`W011`) | - |
| Headers | A typed struct per documented status | `Content-Type`, and a header that is not a single readable value (`W011`) | - |

## Security

| Construct | Supported | Warned | Rejected |
| --- | --- | --- | --- |
| `http` bearer and basic, `apiKey` | A typed setter per scheme, attached to the operations that require it | - | Other `http` schemes, and undeclared schemes (`E012`) |
| `oauth2`, `openIdConnect` | The caller supplies the token, sent as bearer | - | - |
| `mutualTLS` | Always satisfied; configure the certificate on the HTTP client | Nothing is attached (`W011`) | - |
| `$ref` to a scheme | One level deep, within the same document | - | Chained, missing, or outside that document (`E004`) |

## Generation

| Construct | Supported | Warned | Rejected |
| --- | --- | --- | --- |
| Omit and keep rules | Exact and glob rules, and auto-carve | Each removed construct (`W009`) | A rule that matches nothing (`E019`), or a result that is not valid (`E020`) |
| Runtime dependencies | Your `Cargo.toml` is audited against what the API needs; `spargen deps <spec>` prints it. Inheriting a required crate therefore satisfies the audit | The audit was skipped because the manifest was not found (`W012`) | A dependency that is missing, out of range, or misconfigured (`E023`; see `spargen explain E023`) |
| Cargo integration | Rebuild triggers under a build script | Not running in a build script (`W013`) | `Required`, but unavailable (`E024`) |
| Build cache | Regenerates when an input, the configuration or the output changes | The cache record could not be written (`W016`) | - |

## Targets

Native targets get the async client and, if you opt in, a blocking one. `wasm32-unknown-unknown` is
supported through reqwest's `fetch` backend, with these limits:

- There is no blocking client.
- `tokio`, which only the blocking client needs, must be declared for native targets only.
- Connect and read timeouts are ignored; the total timeout applies.
- Streams may arrive in larger pieces, because the browser may buffer them.
- `error_body_cap` limits how much of an error body is kept, not how much is read.
