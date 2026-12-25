# Runtime & Ergonomics

Every generated client carries its own runtime, embedded as a private module. This page covers what
that runtime can do. The full contract of each part is in its source, linked from its section.

## Dependencies

Every client needs `reqwest` (default features off), `http`, `http-body`, `url`, `serde`,
`serde_json`, `bytes` and `secrecy`. The rest depends on what your API uses:

| Your API has | It also needs |
| --- | --- |
| [Streaming](#streaming) or [binary downloads](#binary-content) | `futures-core`, and reqwest's `stream` feature |
| [XML bodies](#xml-bodies) | `quick-xml` |
| [Dates](#uuid-and-dates) | `time`, `jiff` or `chrono`, as configured |
| [UUIDs](#uuid-and-dates) | `uuid` |
| A model holding raw bytes | `bytes`' `serde` feature |
| [The blocking client](#blocking-feature-blocking), if you opt in | `tokio`, on native targets only |

[`spargen deps`](./cli.md#spargen-deps) prints the exact block for your spec.

## The transport seam

`HttpBackend` is the one step that sends a request: it takes an `http::Request<HttpBody>` and returns an
`http::Response<HttpBody>`. Replace or wrap it to change how requests are sent without touching the
typed API:

```rust,ignore
let client = Client::with_backend(Arc::new(my_backend), "https://api.example.com")?;
```

- `ReqwestBackend` is the default. [Retry](#retry) and [middleware](#middleware) are backends that wrap
  another, so they nest.
- Your own backend reports failures as a `TransportError`, which becomes the matching `Error` variant.
- Each request carries its `ops::Operation` as an extension, so a backend can route, sign or measure
  by operation instead of by path.
- To send a request yourself, use `{method}_request` and `decode_{method}`. Only the
  operation method itself replays a call whose refreshable credential was rejected.

**Redirects.** The default client follows up to ten redirects within the same origin, and refuses any
other as `Error::Redirect`, so your headers never reach another host. A client you pass to
`with_client` keeps its own policy; reqwest's default follows redirects anywhere. In the browser,
`fetch` decides.

### Testing with a mock backend

With `testing = true` in `spargen.toml` (or `Spec::with_testing`), the client includes a `testing` module.
Its mock is registered by operation, so a renamed operation fails to compile instead of going stale:

```rust,ignore
let mock = testing::MockBackend::new()
    .on_get_pet(|call| testing::get_pet::Reply::status_200(&pet(call.path())))
    .on_delete_pet(|_| testing::delete_pet::Reply::status_4xx(409, &problem("pet.busy")));
let client = api::Client::with_backend(Arc::new(mock.clone()), "http://mock")?;

// ... exercise the code under test ...
assert_eq!(mock.calls(ops::GET_PET).len(), 1);
```

- There is a typed reply per documented response. For streams and undocumented responses, use
  `Reply::from_reply(testing::Reply::new(status)…)`.
- `calls(op)` and `all_calls()` return the recorded requests, and clones of a mock share them.
- A request with no handler fails with `Error::RequestConstruction`, naming the operation.

## Timeouts

| Setting | Default | Limits |
| --- | --- | --- |
| `TransportConfig::connect_timeout` | 30 s | DNS, TCP and TLS |
| `TransportConfig::read_timeout` | 5 min | Each wait for more data, streams included |
| `ClientConfig::timeout` | none | The whole request, except for streams |

```rust,ignore
let client = Client::with_config(base_url, |config, transport| {
    transport.connect_timeout = Some(Duration::from_secs(5));
    config.timeout = Some(Duration::from_secs(30));
})?;

// a different total for one call
client.clone().with_timeout(Some(UPLOAD)).add_torrent(&request).await?;
```

- A timeout is `Error::Timeout`, which counts as transient.
- The connect and read timeouts are fixed when the client is built. With `with_client` or
  `with_backend`, what you pass in controls them, and `None` cannot lift a timeout set on it.
- A call that is replayed after a credential refresh gets the total timeout again.
- In the browser, only the total timeout applies.

## Per-call options

```rust,ignore
let page = client
    .clone()
    .with_options(RequestOptions { max_body: Some(PAGE_LIMIT), ..RequestOptions::default() })
    .sync_feed(&params)
    .await?;
```

| Option | Effect |
| --- | --- |
| `max_body` | Refuses a larger response as `Error::BodyTooLarge`. Streams are exempt; `max_stream_frame` limits their items. |
| `headers` | Added to each request, unless the request already sets them |
| `extensions` | Passed to your backend with each request |

Set `ClientConfig::max_success_body` to limit every call. By default only binary bodies are limited, to
64 MiB.

## Retry

`RetryBackend` wraps a backend and asks your `RetryPolicy` what to do after each attempt. The policy
supplies the timer; the runtime has none. The
[petstore example](https://github.com/getkono/spargen/tree/master/examples/petstore) has a complete one
using tokio.

- `RetryOutcome::is_transient()` is true only when repeating the request is also safe: an idempotent
  method, or an `Idempotency-Key` header. A plain `POST` or `PATCH` may already have been applied.
- `RetryOutcome::backoff(attempt, base, max, now)` is exponential and never shorter than the server's
  `Retry-After`, even if that exceeds `max`.
- `full_jitter(backoff, unit)` spreads out clients that failed together. You supply the random number.
- A streamed request body cannot be sent twice, so it is never retried.

Choose a `base` and `max` longer than the outages you expect, or every retry lands in the same one.
Source: [`retry`](https://github.com/getkono/spargen/blob/master/support-runtime/src/retry.rs).

## Problem details

`Error::problem()` reads the [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457) fields of an error
body, whichever operation failed:

```rust
fn log_problem<E: api::ApiErrorProblem>(error: &api::Error<E>) {
    if let Some(problem) = error.problem() {
        eprintln!("{}: {:?}", problem.problem_type_or_blank(), problem.detail);
    }
}
```

- Fields the RFC does not define, such as a validation problem's `errors`, are in `problem.extensions`.
- It also reads a 4xx or 5xx body that did not match its schema or had an undocumented status, unless
  the body was cut off by the size limit.
- Any JSON object is read this way, so an API that does not use problem details can still return
  `Some`.

A string `type` that the spec does not list still decodes, because string enums are open by default.
`open_narrowing` does the same for integers and booleans, where a response body's own schema narrows
them. It does not reach into `$ref` targets, unions, requests or parameters.

## Middleware

`MiddlewareBackend` runs a chain of `Middleware` around a backend. Each one can change the request, read
the response, or answer without calling `Next::run`. The first one is outermost. Put the chain inside a
`RetryBackend` to run it on every attempt, or outside to run it once.
Source: [`middleware`](https://github.com/getkono/spargen/blob/master/support-runtime/src/middleware.rs).

## Pagination

For APIs that page with `Link: <url>; rel="next"` headers, `client.core().paginate_links::<T>(first_url)`
returns a paginator; call `next_page().await` until it ends.

- It sends no credentials of its own. The source shows how to add them.
- It never follows a link to another origin, and fails with `Error::PaginationOriginChanged` instead.
- For cursor or offset paging, loop over the generated operation.

Source: [`paginate`](https://github.com/getkono/spargen/blob/master/support-runtime/src/paginate.rs).

## Streaming

An operation that returns Server-Sent Events, newline-delimited JSON or a JSON Text Sequence gives you
an `EventStream<T>`. Read it with `next().await`, or as a `futures_core::Stream`. Drop it to cancel.

For SSE, `last_event_id()` and `reconnect_delay()` return the latest `id:` and `retry:` values. An event
cut off by the end of the body is discarded, as the SSE specification requires.

**Reconnecting** is opt-in, through `with_reconnect(Arc<dyn ReconnectPolicy>)`:

- Your policy sets the limits and the waits.
- Each reconnect fetches fresh credentials and sends `Last-Event-ID`.
- If the request cannot be sent again, `with_reconnect` returns the stream with an error, and you can
  keep reading it. `can_reconnect()` tells you in advance.
- A `204` ends the stream normally.

## Blocking (feature `blocking`)

`BlockingClient` is for code without an async runtime. It exists only if your crate declares a
`blocking` feature; `spargen deps` prints the lines to add. It is not available on wasm32.

Do not call it from async code, where it panics. `BlockingRuntime::try_block_on` returns an error
instead. Creating or dropping one there is fine.
Source: [`blocking`](https://github.com/getkono/spargen/blob/master/support-runtime/src/blocking.rs).

## WebAssembly

Clients compile for `wasm32-unknown-unknown` and use the browser's `fetch`. The
[support matrix](./support-matrix.md#targets) lists the limits.

## XML bodies

`application/xml` and `text/xml` bodies work like JSON ones, using `quick-xml`.
Source: [`xml`](https://github.com/getkono/spargen/blob/master/support-runtime/src/xml.rs).

## Format mappings

| Schema | Rust |
| --- | --- |
| `integer` with `format: int32` | `i32` |
| `integer` with `format: uint8`, `uint16`, `uint32` or `uint64` | `u8`, `u16`, `u32` or `u64` |
| Any other `integer` | `i64` |
| `number`, with any format | `f64` |
| `boolean` | `bool` |
| `string`, with a format not listed below | `String` |

By default, `serde_json` may read a float as a neighbouring value. If you need exact floats, enable its
`float_roundtrip` feature in your own `Cargo.toml`.

### `uuid` and dates

`format: uuid` is `uuid::Uuid`, or `String` with `uuid = false`.

`format: date-time` and `date` become `DateTime` and `Date` newtypes around the crate you choose with
`datetime`:

| Backend | `DateTime` holds | `Date` holds |
| --- | --- | --- |
| `time` (default) | `time::OffsetDateTime` | `time::Date` |
| `jiff` | `jiff::civil::DateTime` and its `Offset` | `jiff::civil::Date` |
| `chrono` (deprecated, `W017`) | `chrono::DateTime<FixedOffset>` | `chrono::NaiveDate` |
| `string` | `String`, no newtype | `String`, no newtype |

- All backends read and write the same RFC 3339 text and keep the original offset, so switching does
  not change what is sent.
- The newtypes convert with `From`, parse with `FromStr`, and compare as instants. All but `jiff`'s
  `DateTime` also `Deref` to the inner type.
- `jiff::Timestamp` ends just before RFC 3339's last instants, so `to_timestamp()` can fail.

Source: [`datetime`](https://github.com/getkono/spargen/blob/master/support-runtime/src/datetime.rs).

### Binary content

| Schema | Whole body | Multipart part | Inside JSON, XML or a form |
| --- | --- | --- | --- |
| `format: binary` | `Bytes` | `Bytes` | `String` (`W001`) |
| `contentEncoding: base64` or `base64url` | `Bytes` | a bytes newtype | a bytes newtype, encoded for you |

**Uploads** take `Bytes`, `Vec<u8>`, or a streamed body:

```rust,ignore
client.put_blob(Bytes::from(sealed)).await?;              // in memory
client.put_blob(HttpBody::wrap(paced_upload)).await?;     // streamed as it is read
```

A streamed upload is sent once, with no retry or replay, and is not available in the browser.

**Downloads** are read whole, up to 64 MiB by default. For larger ones, use the operation's `_stream`
method, which returns a `ByteStream`:

```rust,ignore
let blob = client.get_blob_stream(id).await?.into_inner();
let bytes = blob.collect_bounded(MAX_BLOB).await.map_err(Error::widen)?;
```

- Read it in pieces with `next()`, whole with `collect_bounded(limit)`, or take the `HttpBody` with
  `into_body()`.
- The total timeout and body limits do not apply to it. The connect and read timeouts do.
- If the operation documents several success statuses, it returns an enum whose binary variants hold a
  `ByteStream`.
