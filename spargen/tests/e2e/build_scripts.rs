//! The consumer manifest audit seen from a real build script: the warnings only a build script can
//! raise, the audit a cache hit or a `check` reruns, and the rebuild triggers Cargo records; and
//! the consumer crate and helpers those fixtures share with `check_with`.

use super::*;

/// `W012` fires only where `under_build_script()` is true and no consumer manifest is discoverable
/// — a combination no plain test process can reach, because Cargo always sets
/// `CARGO_MANIFEST_DIR`. A real build script that clears it exercises the branch honestly rather
/// than through a stubbed environment, and proves the run still generates: an un-audited build is
/// degraded, not failed.
#[test]
fn a_build_script_with_no_discoverable_manifest_warns_and_still_generates() {
    let temp = build_script_consumer(
        "unauditable-consumer",
        r#"fn main() {
    // Cargo always sets these for a build script, which is exactly why the "no manifest" branch
    // is otherwise unreachable. Clearing them here is the honest way to reach it.
    std::env::remove_var("CARGO_MANIFEST_PATH");
    std::env::remove_var("CARGO_MANIFEST_DIR");

    // Resolved at compile time, so clearing the runtime variable above cannot affect it.
    let build = spargen::Spec::new(concat!(env!("CARGO_MANIFEST_DIR"), "/openapi.yaml"))
        .build(concat!(env!("OUT_DIR"), "/generated.rs"));
    let report = spargen::generate(&build);
    assert!(
        report
            .diagnostics()
            .iter()
            .any(|d| d.code == spargen::Code::RuntimeAuditSkipped),
        "expected W012: {report:#?}"
    );
    assert!(report.outcome().is_success(), "{report:#?}");
}
"#,
    );

    let output = fixture_cargo(&temp.path().join("consumer"))
        .arg("check")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "build script must warn and still generate:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A build script whose cache record cannot be written once its module is still generates: the
/// module stands, a `W016` says the record is missing, and nothing rejects the run. The cache
/// lives under `OUT_DIR/spargen`, which only a real build script has; a regular file in that
/// directory's place stops the record's write and nothing else.
#[test]
fn a_build_script_whose_cache_record_cannot_be_written_warns_and_still_generates() {
    let temp = build_script_consumer(
        "unwritable-cache-consumer",
        r#"fn main() {
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let cache = out_dir.join("spargen");
    if cache.is_dir() {
        std::fs::remove_dir_all(&cache).unwrap();
    }
    std::fs::write(&cache, "").unwrap();

    let output = out_dir.join("generated.rs");
    let build = spargen::Spec::new(concat!(env!("CARGO_MANIFEST_DIR"), "/openapi.yaml"))
        .build(output.to_str().unwrap());
    let report = spargen::generate(&build);
    assert_eq!(report.outcome(), spargen::Outcome::Generated, "{report:#?}");
    assert!(report.errors().next().is_none(), "{report:#?}");
    assert!(
        report
            .diagnostics()
            .iter()
            .any(|d| d.code == spargen::Code::CacheWriteFailed),
        "expected W016: {report:#?}"
    );
    assert!(std::fs::read_to_string(&output).unwrap().contains("pub fn ping"));
}
"#,
    );

    let output = fixture_cargo(&temp.path().join("consumer"))
        .arg("check")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "build script must warn and still generate:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A consumer crate whose manifest declares every dependency the `/ping` spec needs, with
/// `build_rs` as its build script, ready for [`fixture_cargo`]. The build script asserts its
/// expectations itself: the consumer manifest is reached only from a real build script, because
/// the facade reads it from the environment Cargo gives one.
pub(super) fn build_script_consumer(name: &str, build_rs: &str) -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let crate_dir = temp.path().join("consumer");
    std::fs::create_dir_all(crate_dir.join("src")).unwrap();
    let spargen_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::write(
        crate_dir.join("Cargo.toml"),
        format!(
            r#"[package]
name = "{name}"
version = "0.0.0"
edition = "2021"

[dependencies]
bytes = "1.12.1"
http = "1.4.2"
http-body = "1.0.1"
reqwest = {{ version = "0.13.5", default-features = false }}
secrecy = "0.10.3"
serde = {{ version = "1.0.230", features = ["derive"] }}
serde_json = "1.0.157"
url = "2.5.9"

[build-dependencies]
spargen = {{ path = {spargen_path:?}, default-features = false }}

[workspace]
"#
        ),
    )
    .unwrap();
    std::fs::write(crate_dir.join("build.rs"), build_rs).unwrap();
    std::fs::write(crate_dir.join("src/lib.rs"), "").unwrap();
    std::fs::write(
        crate_dir.join("openapi.yaml"),
        r#"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
servers: [ { url: https://example.com } ]
paths:
  /ping:
    get: { operationId: ping, responses: { "204": { description: OK } } }
"#,
    )
    .unwrap();
    temp
}

/// The build-script helpers both fixtures below share: the consumer manifest, the edit that drops
/// `secrecy` from it, and the assertion that a report is rejected by `E023` alone, naming the
/// dropped crate.
pub(super) const BUILD_SCRIPT_HELPERS: &str = r#"
fn manifest() -> std::path::PathBuf {
    std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("Cargo.toml")
}

/// Run `body` with `secrecy` dropped from the consumer manifest, restoring it afterwards.
fn without_secrecy<T>(body: impl FnOnce() -> T) -> T {
    let complete = std::fs::read_to_string(manifest()).unwrap();
    let missing = complete.replace("secrecy = \"0.10.3\"\n", "");
    assert_ne!(missing, complete, "the fixture manifest must declare `secrecy`");
    std::fs::write(manifest(), missing).unwrap();
    let result = body();
    std::fs::write(manifest(), complete).unwrap();
    result
}

fn assert_rejected_for_secrecy(report: &spargen::Report) {
    assert_eq!(report.outcome(), spargen::Outcome::Rejected, "{report:#?}");
    let errors: Vec<_> = report.errors().collect();
    assert!(
        !errors.is_empty()
            && errors
                .iter()
                .all(|d| d.code == spargen::Code::RuntimeDependencyContract),
        "only E023 may reject: {report:#?}"
    );
    assert!(
        errors.iter().any(|d| d.message.contains("secrecy")),
        "E023 must name the dropped crate: {report:#?}"
    );
}
"#;

/// A cache hit replays the recorded run but audits the consumer manifest afresh, because the
/// manifest is no fingerprint input: a dependency dropped since the module was generated rejects
/// the replay. The build script generates, shows the next run is a cache hit, drops `secrecy` from
/// its own manifest and runs again over unchanged inputs, which is the same cache hit, and so only
/// the rerun audit can reject it. With the manifest restored, the record still hits.
#[test]
fn a_cache_hit_rejects_when_the_consumer_manifest_no_longer_satisfies_the_audit() {
    let build_rs = format!(
        r#"fn main() {{
    let build = spargen::Spec::new(concat!(env!("CARGO_MANIFEST_DIR"), "/openapi.yaml"))
        .build(concat!(env!("OUT_DIR"), "/generated.rs"));
    let first = spargen::generate(&build);
    assert_eq!(first.outcome(), spargen::Outcome::Generated, "{{first:#?}}");
    let hit = spargen::generate(&build);
    assert_eq!(hit.outcome(), spargen::Outcome::Cached, "{{hit:#?}}");

    let replayed = without_secrecy(|| spargen::generate(&build));
    assert_rejected_for_secrecy(&replayed);

    let restored = spargen::generate(&build);
    assert_eq!(restored.outcome(), spargen::Outcome::Cached, "{{restored:#?}}");
}}
{BUILD_SCRIPT_HELPERS}"#
    );
    let temp = build_script_consumer("cache-hit-audit-consumer", &build_rs);

    let output = fixture_cargo(&temp.path().join("consumer"))
        .arg("check")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "the build script's assertions failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// `check` from a build script audits the consumer manifest, so a missing runtime dependency is an
/// `E023` rejection before any code is generated. The same `check` over the complete manifest is
/// clean, so the rejection is the dropped dependency's.
#[test]
fn check_in_a_build_script_rejects_a_consumer_missing_a_runtime_dependency() {
    let build_rs = format!(
        r#"fn main() {{
    let spec = spargen::Spec::new(concat!(env!("CARGO_MANIFEST_DIR"), "/openapi.yaml"));
    let complete = spargen::check(&spec);
    assert_eq!(complete.outcome(), spargen::Outcome::Clean, "{{complete:#?}}");

    let missing = without_secrecy(|| spargen::check(&spec));
    assert_rejected_for_secrecy(&missing);

    let required = spargen::check_with(&spec, spargen::CargoIntegration::Required);
    assert_eq!(required.outcome(), spargen::Outcome::Clean, "{{required:#?}}");
    let required_missing = without_secrecy(|| {{
        spargen::check_with(&spec, spargen::CargoIntegration::Required)
    }});
    assert_rejected_for_secrecy(&required_missing);
}}
{BUILD_SCRIPT_HELPERS}"#
    );
    let temp = build_script_consumer("check-audit-consumer", &build_rs);

    let output = fixture_cargo(&temp.path().join("consumer"))
        .arg("check")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "the build script's assertions failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// What the build script of every fixture package whose build directory starts with `prefix`
/// printed.
///
/// Cargo 1.100 moved this output from `build/<package>-<hash>/output` to
/// `build/<package>/<hash>/run/stdout`. Both are read, since the toolchain floats.
pub(super) fn build_script_output(prefix: &str) -> String {
    let build = fixture_target_dir().join("debug/build");
    let flat = std::fs::read_dir(&build)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .map(|entry| entry.path().join("output"));
    let nested = std::fs::read_dir(build.join(prefix.trim_end_matches('-')))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path().join("run/stdout"));
    flat.chain(nested)
        .filter_map(|output| std::fs::read_to_string(output).ok())
        .collect()
}

/// The rebuild triggers a build script prints, read from the output Cargo recorded for it (#1350).
/// `check` names what `generate` would, bar the output module: the spec, the file it references,
/// and the manifest and lockfile the audit read (the consumer is `publish = false`, so its lockfile
/// is audited). A `generate` whose referenced file fails to parse names that file, not the root
/// spec alone, so a build script that tolerates the rejection reruns once it is fixed.
#[test]
fn a_build_script_names_every_input_to_cargo_from_check_and_from_a_failed_load() {
    let temp = build_script_consumer(
        "rerun-directives-consumer",
        r#"fn main() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let checked = spargen::check(&spargen::Spec::new(format!("{dir}/openapi.yaml")));
    assert_eq!(checked.outcome(), spargen::Outcome::Clean, "{checked:#?}");

    let out_dir = std::env::var("OUT_DIR").unwrap();
    let broken = spargen::Spec::new(format!("{dir}/broken.yaml"))
        .build(format!("{out_dir}/generated.rs"));
    let rejected = spargen::generate(&broken);
    assert_eq!(rejected.outcome(), spargen::Outcome::Rejected, "{rejected:#?}");
}
"#,
    );
    let crate_dir = temp.path().join("consumer");
    let manifest = std::fs::read_to_string(crate_dir.join("Cargo.toml")).unwrap();
    std::fs::write(
        crate_dir.join("Cargo.toml"),
        manifest.replace(
            "edition = \"2021\"\n",
            "edition = \"2021\"\npublish = false\n",
        ),
    )
    .unwrap();
    std::fs::create_dir(crate_dir.join("schemas")).unwrap();
    std::fs::write(
        crate_dir.join("openapi.yaml"),
        r#"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
servers: [ { url: https://example.com } ]
paths:
  /ping:
    get:
      operationId: ping
      responses:
        "200":
          description: OK
          content: { application/json: { schema: { $ref: "schemas/pong.yaml" } } }
"#,
    )
    .unwrap();
    std::fs::write(crate_dir.join("schemas/pong.yaml"), "type: string\n").unwrap();
    std::fs::write(
        crate_dir.join("broken.yaml"),
        r#"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths: {}
components: { schemas: { Pet: { $ref: "schemas/pet.yaml" } } }
"#,
    )
    .unwrap();
    std::fs::write(crate_dir.join("schemas/pet.yaml"), "type: [unclosed\n").unwrap();

    let output = fixture_cargo(&crate_dir).arg("check").output().unwrap();
    assert!(
        output.status.success(),
        "the build script's assertions failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let recorded = build_script_output("rerun-directives-consumer-");
    let named: Vec<&str> = recorded
        .lines()
        .filter_map(|line| line.strip_prefix("cargo:rerun-if-changed="))
        .collect();
    let dir = crate_dir.to_str().unwrap();
    let path = |file: &str| format!("{dir}/{file}");
    // `check`'s inputs, sorted, then the manifests the audit read, sorted.
    assert!(named.len() > 4, "too few rebuild triggers:\n{recorded}");
    assert_eq!(
        named[..4],
        [
            path("openapi.yaml"),
            path("schemas/pong.yaml"),
            path("Cargo.lock"),
            path("Cargo.toml"),
        ],
        "{recorded}"
    );
    // The failed `generate`: what its load read, and the output module.
    let (inputs, outputs): (Vec<&str>, Vec<&str>) =
        named[4..].iter().partition(|named| named.starts_with(dir));
    assert_eq!(
        inputs,
        [path("broken.yaml"), path("schemas/pet.yaml")],
        "{recorded}"
    );
    assert!(
        matches!(outputs[..], [output] if output.ends_with("/out/generated.rs")),
        "{recorded}"
    );
}
