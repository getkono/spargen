# Generated API & Guarantees

What every generated client looks like, and what spargen promises about it. For a first example, see
[Getting Started](./getting-started.md#the-generated-client-api).

## Generated surface

| Item | What it holds |
| --- | --- |
| `Client` | One `async` method per operation. `Clone` and `Debug`. |
| `BlockingClient` | The same operations without `async`, behind your crate's [`blocking` feature](./runtime.md#blocking-feature-blocking) |
| `types` | A model per schema |
| `ops` | A constant per operation, such as `ops::GET_PET`, with its `id`, `method` and `path_template` |
| `servers` | A builder per templated server URL |
| `testing` | An optional [mock backend](./runtime.md#testing-with-a-mock-backend) |

### Creating a client

| Constructor | Use it to |
| --- | --- |
| `Client::new(base_url)` | Start with the defaults |
| `Client::with_config(base_url, …)` | Set [timeouts and body limits](./runtime.md#timeouts) |
| `Client::with_client(client, base_url)` | Bring your own `reqwest::Client`, for TLS, proxies or certificates |
| `Client::with_backend(backend, base_url)` | Add [retry, middleware](./runtime.md#the-transport-seam) or another transport |
| `Client::with_default_server()` | Use the server the spec declares, if it declares one |

The base URL must be `http` or `https`. To change a setting for some calls, derive a client:
`client.clone().with_timeout(…)`, `.with_options(…)` or `.with_base_url(…)`.

### Calling an operation

```rust,ignore
client.get_pet("1").await?;                                             // path parameters are positional
client.list_pets(ListPetsParams::default().limit(20)).await?;           // all other parameters optional
client.search(SearchParamsRequired { from, to }).await?;                // some required
client.search(SearchParams::from(SearchParamsRequired { from, to }).limit(20)).await?;
client.add_pet(PetRequired { id, name }).await?;                        // a request body
```

Required parameters are named where you call, so two of the same type cannot be swapped by accident.
An optional body is an `Option<&T>`.

Each operation also has companions, for when you need only part of the call:

| Method | Does |
| --- | --- |
| `{method}_url` | Returns the URL without sending anything or adding credentials, for a browser or media player |
| `{method}_request` | Builds the exact request, credentials included, without sending it |
| `decode_{method}` | Decodes a response you obtained yourself |
| `{method}_stream` | Returns a [binary body](./runtime.md#binary-content) unread, as a `ByteStream` (`Client` only) |

A value that would send a different request is refused before anything is sent: an empty path value, a
NaN or infinite number, or a cookie value that could split into another cookie.

A success is only a 2xx status that the spec documents (or `default`, if it documents no 2xx). Any
other status is an error, even a different 2xx. `Accept` asks for the media types the client decodes.

Documented response headers get a typed struct per status, which you read from the response with
`from_response` or `from_headers`.

### Models

- A struct with required fields is built from its `…Required` struct, and one without has `new()` and
  `Default`. Both have a `with_<field>(value)` setter per optional field, and all models are
  `PartialEq`.
- An optional field is `Option<T>`, and a `null` it does not allow fails to decode. If it is also nullable, it is `Nullable<T>`, which tells `Absent`
  from `Null`; `with_<field>_null()` sends the `null` that clears a value in a PATCH.
- A field with a schema `default` stays `None` when absent. `<field>_or_default()` returns the
  default, which is never sent back to the server.

### Enums and unions

By default a string enum accepts values the spec does not list, so a server can add one without
breaking your client:

```rust,ignore
match pet.status {
    Status::Available => …,
    Status::Sold => …,
    Status::Unknown(value) => log(value.as_str()),
}
```

- Every string enum has `ALL`, `as_str()`, `Display` and `FromStr`. A listed value is never `Unknown`.
- With `closed_enums`, there is no `Unknown`, the enum is `Copy`, and an unlisted value is
  `Error::Decode`.
- Integer and boolean enums are newtypes with a constant per listed value.
- A discriminated union rejects an unlisted tag, unless `open_unions` adds an `Unknown` variant.

### Credentials and shared headers

Each security scheme has setters named after it. For a scheme called `bearerAuth`:

| Setter | Registers |
| --- | --- |
| `with_bearer_auth(token)` | A fixed `SecretString`; a basic scheme takes a username and password |
| `with_bearer_auth_provider(provider)` | An async source of tokens |
| `with_bearer_auth_refreshable(token, is_rejection, on_rejected)` | A token to refresh when the server rejects it; the call is then sent once more |
| `without_bearer_auth()` | Nothing; it removes the credential |

Where an operation accepts alternatives, the client uses the first one whose schemes are all
registered. If none is, the call fails before anything is sent, unless security is optional and
nothing at all is registered for the alternatives, in which case it goes out anonymously.

For a header that every operation repeats, such as an API version, name it with
`Spec::add_bound_header("X-Api-Version")` and set it once with `Client::with_bound_header(name, value)?`.

### Errors

Every operation returns the same `Error<E>`, where `E` is the operation's documented error type:

| Variant | Meaning |
| --- | --- |
| `Error::Api` | An error response the spec documents, decoded |
| `Error::UnexpectedStatus` | A status the spec does not document, with the raw body |
| `Error::Decode` | A body that does not match its schema, with the path to the problem |
| `Error::BodyTooLarge` | A body over the configured limit |
| `Error::RequestConstruction` | The request could not be built; see below |
| `Error::Transport` | The connection failed |
| `Error::Timeout` | A connect, read or total timeout passed |
| `Error::Protocol` | An HTTP protocol failure |
| `Error::Redirect` | A redirect was refused or could not be followed |
| `Error::InterruptedBody` | The connection dropped partway through a body |
| `Error::PaginationCycle` | A `next` link returned to a page already fetched |
| `Error::PaginationOriginChanged` | A `next` link pointed to another origin |

`Error::RequestConstruction` holds a `RequestError`:

| Variant | Meaning |
| --- | --- |
| `RequestError::MissingCredential` | A required scheme has no credential |
| `RequestError::CredentialMismatch` | The credential is the wrong kind for its scheme |
| `RequestError::InvalidBasicUsername` | A basic username contains `:` |
| `RequestError::CredentialProvider` | A token provider failed |
| `RequestError::MissingBoundParameter` | A required bound header has no value |
| `RequestError::Other` | Anything else, such as a refused parameter value |

These methods work on any operation's error:

- `status()` and `headers()` describe the response, where there was one.
- `api_body()` returns the typed body when all documented errors share one type.
- `problem()` reads [RFC 9457 problem details](./runtime.md#problem-details).
- `is_transient()` says whether the failure may pass on its own.

### Names

A name that would collide with another gets a stable suffix, such as `Unknown85da5782`. When two spec
names map to one Rust name, the one already spelled that way keeps it. Adding such a name can
therefore move the plain name to a different field; `spargen diff` reports that as breaking
(`identifier-rebound`).

## Design guarantees

- **Freestanding.** The runtime is embedded in the generated module. No spargen crate appears in your
  runtime dependency tree.
- **Deterministic.** The same spargen version, spec and configuration give byte-identical output.
- **Nothing silent.** Every construct is [supported, warned about, or rejected](./support-matrix.md),
  and a typed schema never quietly becomes `serde_json::Value`.
- **No `serde(untagged)`.** It takes the first variant that matches, which can misread data. Unions
  use generated decoders instead.
- **Works in any crate.** Output compiles under every Rust edition and can be used with `include!`.
- **Safe by default.** Generated code forbids `unsafe`, `Debug` hides secrets, and error bodies are
  kept only up to 64 KiB unless you change the limit.

## Versioning

Spargen's semver covers the public API of the generated code. A release that changes generated
signatures, types or variants is major, an invisible change to the output is minor, and a fix inside
the generator is a patch.

[`spargen diff`](./cli.md#spargen-diff) classifies changes to your spec by the same rule. Adding a field or
variant counts as major, because code may match on it exhaustively.
