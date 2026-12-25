# CLI Reference

```bash
cargo install spargen --features cli
```

The CLI analyses specs and vendors remote references. It does not generate code: that happens in
[`build.rs` or the macro](./getting-started.md#generate-a-client).

```text
A compile-time-correct Rust client generator for OpenAPI 3.1.x and 3.2.x.

Usage: spargen <COMMAND>

Commands:
  check    Audit a spec's feature support without generating code
  deps     Print the `[dependencies]` block generated output from this spec requires
  lock     Fetch, vendor, and hash-pin remote `$ref`s into `spargen.lock` (the only networked step)
  explain  Show extended documentation for a diagnostic code
  diff     Report the semver impact of regenerating the client from a newer spec
  help     Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version
```

Every command also takes `--format <human|json>`.

## Cargo features

Neither feature changes the generated code.

| Feature | Default | What it adds |
| --- | --- | --- |
| `cli` | off | The `spargen` binary. Implies `remote-fetch`. |
| `remote-fetch` | off | Fetching for `spargen::vendor` and `spargen lock`, the only code that uses the network. |

To vendor remote references from Rust without the CLI:

```toml
[build-dependencies]
spargen = { version = "0.8", features = ["remote-fetch"] }
```

## Commands and shared options

`check`, `deps`, `lock` and `diff` accept the options below. `lock` uses only `--config` and
`--batch-cap`, and accepts the rest without effect.

### `spargen.toml` reference

The file sits beside the spec. The CLI and `generate_api!` read it automatically, and `build.rs` reads
it with `Spec::discover_config_file()`. `--config <path>` points the CLI elsewhere. Every key is
optional, and an unknown key is an error.

| Key | Default | Flag | Effect |
| --- | --- | --- | --- |
| `uuid` | `true` | `--uuid` | Map `format: uuid` to `uuid::Uuid` |
| `datetime` | `"time"` | `--datetime` | Crate for dates: `"time"`, `"jiff"`, `"string"` for none, or `"chrono"` (deprecated, `W017`) |
| `carve` | `false` | `--carve` | [Drop unsupported constructs](./compatibility.md#auto-carve) instead of failing |
| `open_narrowing` | `false` | `--open-narrowing` | Accept unlisted integer and boolean values [in response bodies](./runtime.md#problem-details) |
| `open_unions` | `false` | `--open-unions` | Give discriminated unions an `Unknown` variant, unless they have a `defaultMapping` |
| `closed_enums` | `false` | `--closed-enums` | Generate [string enums](./generated-api.md#enums-and-unions) without their `Unknown` variant |
| `verbatim_docs` | `false` | `--verbatim-docs` | Copy the spec's prose into rustdoc unchanged, instead of fixing links and HTML that rustdoc would warn about |
| `testing` | `false` | `--testing` | Emit the [`testing` module](./runtime.md#testing-with-a-mock-backend) |
| `batch_cap` | `100` | `--batch-cap` | Diagnostics collected before the report is truncated |
| `error_body_cap` | `65536` | `--error-body-cap` | Bytes of an error body to keep |
| `bound_headers` | `[]` | `--bound-header` | Headers [set once on the client](./generated-api.md#credentials-and-shared-headers) |
| `[[omit]]` | none | `--omit-path`, `--omit-operation`, `--omit-component`, `--omit-pointer` | [Leave parts of the spec out](./compatibility.md) |
| `[[keep]]` | none | `--keep-operation` | [Generate only these operations](./compatibility.md#keep-rules-allow-list) |

### Flags and `spargen.toml`

Flags are applied over the file:

- Each on/off flag has a `--no-` form, so `--no-carve` overrides `carve = true`.
- `--datetime` and the caps replace the file's value.
- Omit, keep and bound-header flags add to the file's lists.

### Exit status

| Status | Meaning |
| --- | --- |
| `0` | Success, warnings included |
| `1` | The spec was rejected, or output could not be written |
| `2` | The command line did not parse |
| `3` | A configuration or flag value was invalid, or `explain` was given an unknown code |
| `4` | `diff --exit-code` found a breaking change |

Closing the output early, as in `spargen diff … | head -1`, is not an error.

## `spargen check`

```bash
spargen check <SPEC> [OPTIONS]
```

Reports everything generation would, without writing code. Each diagnostic names its file, line and
column where they are known.

From Rust, use `spargen::check(&spec)`. In a build script, both forms also check the package's
`Cargo.toml` (`E023`); pass `CargoIntegration::Off` to `spargen::check_with` if that package is not the
one using the client.

## `spargen deps`

```bash
spargen deps <SPEC> [OPTIONS]
```

Prints the `[dependencies]` block the generated client needs, with the versions and features the
[build-time check](./getting-started.md#runtime-dependency-contract) accepts.

To use the blocking client, uncomment the `tokio` entry and the `blocking` feature it prints. If your
manifest already has a `[features]` table or that dependency table, merge the entries into it.

## `spargen lock`

```bash
spargen lock <SPEC> [OPTIONS]
```

Downloads every remote `$ref` into `.spargen/vendor/` and pins its hash in `spargen.lock`. This is the
only step that uses the network. Commit both, along with the spec.

- Up to ten redirects are followed, but never from `https` to `http`. Documents over 64 MiB are refused.
- A failed fetch is `E025`. That document keeps its earlier pin and copy, so builds still work.
- `spargen.lock` is replaced last, so a failed write leaves the earlier lock intact.

### TLS

Fetches use rustls with its defaults and the bundled Mozilla roots. A server that rustls refuses is
`E025`, and a rustls upgrade can refuse a non-conformant server that an older version accepted.
[`tls_strictness.rs`](https://github.com/getkono/spargen/blob/master/spargen/tests/tls_strictness.rs)
pins the one strictness an advisory named (RUSTSEC-2026-0285).

## `spargen explain`

```bash
spargen explain E013
```

Prints what a [diagnostic code](./errors.md) means and the cases that cause it. Codes are matched in
any letter case.

## `spargen diff`

```bash
spargen diff <OLD> <NEW> [--exit-code] [OPTIONS]
```

Reports how moving to a new spec would change the generated API:

| Impact | Examples |
| --- | --- |
| `major` | Removing or retyping anything; adding a struct field, an enum or union variant, an optional parameter, or a response header |
| `minor` | Adding an operation, type, server or server variable |
| `patch` | Changes the generated API does not show |

Adding a field or variant is breaking because generated structs and enums can be matched exhaustively.

With `--exit-code`, a breaking change exits `4`, while a spec that cannot be read always exits `1`.
Warnings about either spec go to stderr.

Each spec uses the `spargen.toml` beside it, unless `--config` gives one for both. A changed setting
counts as a change. An omit or keep rule needs to match only one of the two specs.

With `--format json`, the output has a `bump` and a list of `changes`, each with `kind`, `impact`,
`location` and `detail`. New `kind` values may be added, so treat an unknown one by its `impact`.
