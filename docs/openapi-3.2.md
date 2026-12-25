# OpenAPI 3.2 scope

OpenAPI 3.2 is a small extension of 3.1. Both use JSON Schema 2020-12, so spargen validates each
document against its own version's official schema and then lowers both through the same frontend.
This page covers what 3.2 adds; everything else is in the [support matrix](support-matrix.md).

| 3.2 addition | What spargen does |
| --- | --- |
| Root `$self` | Used as the document's base URI for relative references. Remote documents still come only from `spargen.lock`. |
| `QUERY` and `additionalOperations` | Each becomes a client method, sent with its exact HTTP method token. |
| `in: querystring` | Supported as JSON or `application/x-www-form-urlencoded`. It cannot be combined with ordinary query parameters. |
| `style: cookie` | Sent as semicolon-separated pairs, without percent-encoding. |
| `components.mediaTypes` | References are supported. |
| `itemSchema` | Generates a typed stream for SSE, JSON Lines/NDJSON and JSON Text Sequences. If an SSE event's `data` declares `contentMediaType: application/json` and a `contentSchema`, the stream yields that payload type directly. |
| Sequential media with only `schema` | Rejected (`E009`): it describes the whole sequence, and spargen generates only the streaming form. |
| `prefixEncoding`, `itemEncoding`, nested `encoding` | Rejected on multipart (`E009`). An encoding field that has no effect where it is written is `W011`. |
| Discriminator `defaultMapping` | Generates the fallback variant for an absent or unknown tag. A target that does not exist is `E004`; one outside the union is `E007`. A union whose tag is optional must have a `defaultMapping` (`E007`). |
| XML `nodeType` | `attribute` maps to an XML attribute, and restating the default is accepted. A property that is a `$ref` is written as the referenced component's element, not named after the property. A value XML serialization cannot honor is `E009`, or `W006` on a type never sent as XML. |
| Security requirement written as a URI | Resolved like any other reference, after component names. One that resolves to nothing is `E012`. |
| OAuth device flow and metadata | Documentation only. The caller supplies the token. |
| `allowReserved` on headers and cookies | Accepted, with no effect (`W011`) where the value is never encoded. |
| Metadata (`summary`, server `name`, tag `parent` and `kind`) | Carried into rustdoc. A server's `name` also names its generated type. A missing or cyclic tag parent is `E011`. |
| Example `dataValue` and `serializedValue` | Accepted as documentation. |

A 3.1 document that uses a 3.2 field is rejected with `E011`, and the message names the field for
`query`, `additionalOperations`, `defaultMapping` and `nodeType`.

One default differs from the 3.1 specification: an array property in a form or multipart body
is encoded as JSON for both versions, as 3.2 says.

## Structural validation provenance

The official schemas are embedded and never fetched:

- OpenAPI 3.1: `https://spec.openapis.org/oas/3.1/schema/2025-09-15`
- OpenAPI 3.2: `https://spec.openapis.org/oas/3.2/schema/2025-09-17`

Their source URLs and SHA-256 digests sit beside the vendored files in `spargen/src/oas31/spec/`.
