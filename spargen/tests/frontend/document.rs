//! Document-level structure: versions and dialects, operations and path items, specification
//! extensions, and webhooks. What the source parsers make of the text is in `source_parse`.

use super::*;

#[test]
fn e011_official_structure_schema_rejects_missing_info() {
    let spec = "openapi: 3.1.0\npaths: {}\n";
    let report = generate(spec);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(has_code(&report, Code::InvalidInput), "{report:#?}");
}

#[test]
fn e002_a_json_schema_dialect_outside_the_base_is_rejected_at_its_value() {
    let report = generate(
        r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
jsonSchemaDialect: https://example.com/not-the-base
paths: {}
"##,
    );
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(has_code(&report, Code::UnsupportedDialect));
    // The diagnostic must point at the offending value on line 4 (column 20, where the
    // `jsonSchemaDialect` value begins), not at line 1 / the whole file. This pins the
    // span-preserving parser: pre-fix, every node carried the root (whole-file) span.
    let dialect = report
        .diagnostics()
        .iter()
        .find(|d| d.code == Code::UnsupportedDialect)
        .expect("UnsupportedDialect diagnostic");
    let span = dialect.span.expect("dialect diagnostic has a span");
    assert_eq!(span.start.line, 4, "{dialect:#?}");
    assert_eq!(span.start.col, 20, "{dialect:#?}");
}

#[test]
fn oas32_document_with_compatible_constructs_generates() {
    // OpenAPI 3.2 is a compatible superset of 3.1: a 3.2 document using only 3.1-compatible
    // constructs lowers through the same frontend and generates — no `E001`, no warnings.
    let spec = r##"
openapi: 3.2.0
info: { title: T, version: 1.0.0 }
paths:
  /ping:
    get:
      operationId: ping
      responses:
        '200': { description: ok }
"##;
    let report = generate(spec);
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(
        !has_code(&report, Code::UnsupportedOpenApiVersion),
        "{report:#?}"
    );
}

#[test]
fn oas30_document_still_rejected_e001() {
    // Widening to accept 3.2 must not accept 3.0: it uses different schema semantics and stays
    // rejected with `E001`, by `check` as by `generate`, on the first and on a later patch release.
    for version in ["3.0.0", "3.0.3"] {
        let spec =
            format!("openapi: {version}\ninfo: {{ title: T, version: 1.0.0 }}\npaths: {{}}\n");
        let report = generate(&spec);
        assert_eq!(
            report.outcome(),
            Outcome::Rejected,
            "{version}: {report:#?}"
        );
        assert!(
            has_code(&report, Code::UnsupportedOpenApiVersion),
            "{version}: {report:#?}"
        );
    }
}

#[test]
fn malformed_oas31_and_oas32_versions_are_rejected_e001_not_e011() {
    // A value that opens like a supported version but names no release of it is an unsupported
    // version, so it gets `E001` and its version guidance rather than a structure error from the
    // schema its prefix would select; `generate` holds `check` to the same codes.
    for version in ["3.1.x", "3.1.0.1", "3.2.x", "3.2.0.1"] {
        let spec =
            format!("openapi: {version}\ninfo: {{ title: T, version: 1.0.0 }}\npaths: {{}}\n");
        let report = generate(&spec);
        assert_eq!(
            report.outcome(),
            Outcome::Rejected,
            "{version}: {report:#?}"
        );
        assert!(
            has_code(&report, Code::UnsupportedOpenApiVersion),
            "{version}: {report:#?}"
        );
        assert!(
            !has_code(&report, Code::InvalidInput),
            "{version}: {report:#?}"
        );
    }

    // A document with no `openapi` field at all is a structure error for the missing required
    // field, not a version to classify.
    let report = generate("info: { title: T, version: 1.0.0 }\npaths: {}\n");
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(has_code(&report, Code::InvalidInput), "{report:#?}");
    assert!(
        !has_code(&report, Code::UnsupportedOpenApiVersion),
        "{report:#?}"
    );
}

#[test]
fn oas32_retains_the_oas31_base_dialect_identifier() {
    let accepted = r##"
openapi: 3.2.0
info: { title: T, version: 1.0.0 }
jsonSchemaDialect: https://spec.openapis.org/oas/3.1/dialect/base
paths:
  /ping:
    get:
      operationId: ping
      responses:
        '200': { description: ok }
"##;
    let report = generate(accepted);
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(!has_code(&report, Code::UnsupportedDialect), "{report:#?}");

    // The 3.2 prose names only the 3.1 URI, but 3.2's own published document schema gives this one
    // as `jsonSchemaDialect`'s default, so tooling that follows the schema writes it into otherwise
    // valid 3.2 documents. Both spellings are accepted on a 3.2 document.
    let published = accepted.replace(
        "https://spec.openapis.org/oas/3.1/dialect/base",
        "https://spec.openapis.org/oas/3.2/dialect/2025-09-17",
    );
    let report = generate(&published);
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(!has_code(&report, Code::UnsupportedDialect), "{report:#?}");

    // That leniency is scoped to 3.2: a 3.1 document claiming the 3.2 dialect is still wrong.
    let on_31 = published.replace("openapi: 3.2.0", "openapi: 3.1.0");
    let report = generate(&on_31);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(has_code(&report, Code::UnsupportedDialect), "{report:#?}");

    // A Schema Object's own `$schema` names a dialect outright, so both spellings are accepted
    // there. The version rule belongs to `jsonSchemaDialect`, the document-level default.
    let per_schema = accepted.replace(
        "        '200': { description: ok }",
        "        '200':\n          description: ok\n          content:\n            application/json:\n              schema:\n                $schema: https://spec.openapis.org/oas/3.2/dialect/2025-09-17\n                type: object",
    );
    let report = generate(&per_schema);
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(!has_code(&report, Code::UnsupportedDialect), "{report:#?}");

    // A URI that no version of the specification defines stays `E002` either way.
    let nonexistent = accepted.replace("oas/3.1/dialect", "oas/3.2/dialect");
    let report = generate(&nonexistent);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(has_code(&report, Code::UnsupportedDialect), "{report:#?}");
}

/// A Schema Object's own `$schema` naming a dialect that is not the OAS one is `E002` at that
/// `$schema` member, with the document-level `jsonSchemaDialect` left at its default.
#[test]
fn e002_a_schema_resource_with_an_unsupported_dialect_is_rejected_at_its_schema_member() {
    let report = generate(
        r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths: {}
components:
  schemas:
    Legacy:
      $schema: http://json-schema.org/draft-07/schema#
      type: object
"##,
    );
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    let dialects: Vec<(&str, &str)> = report
        .diagnostics()
        .iter()
        .filter(|d| d.code == Code::UnsupportedDialect)
        .map(|d| (d.pointer.as_str(), d.message.as_str()))
        .collect();
    assert_eq!(
        dialects,
        [(
            "/components/schemas/Legacy/$schema",
            "schema resource uses unsupported dialect `http://json-schema.org/draft-07/schema#`"
        )],
        "{report:#?}"
    );
}

#[test]
fn e002_a_schema_objects_own_dialect_is_judged_without_the_document_version() {
    // `spargen explain E002`: a Schema Object's `$schema` other than the two OAS dialect URIs is
    // rejected, and either URI is accepted there on a 3.1 document as on a 3.2 one, since a
    // Schema Object is read without the document's version.
    let spec = |version: &str, dialect: &str| {
        format!(
            r##"
openapi: {version}
info: {{ title: T, version: 1.0.0 }}
paths:
  /ping:
    get:
      operationId: ping
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema:
                $schema: {dialect}
                type: object
"##
        )
    };
    for version in ["3.1.0", "3.2.0"] {
        for dialect in [
            "https://spec.openapis.org/oas/3.1/dialect/base",
            "https://spec.openapis.org/oas/3.2/dialect/2025-09-17",
        ] {
            let report = generate(&spec(version, dialect));
            assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
            assert!(!has_code(&report, Code::UnsupportedDialect), "{report:#?}");
        }
        let report = generate(&spec(version, "http://json-schema.org/draft-07/schema#"));
        assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
        assert!(has_code(&report, Code::UnsupportedDialect), "{report:#?}");
    }
}

/// The plain JSON Schema 2020-12 dialect URI.
const JSON_SCHEMA_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

/// #1452: the plain JSON Schema 2020-12 dialect is the OAS base dialect without the OAS
/// vocabulary, so every keyword it defines is one spargen lowers or reports. It is accepted as
/// `jsonSchemaDialect` and as a Schema Object's own `$schema`, on 3.1 and 3.2 alike, and an
/// ordinary schema under it generates with nothing to report.
#[test]
fn the_plain_json_schema_2020_12_dialect_is_accepted_in_both_positions() {
    let spec = |version: &str, document_dialect: &str, schema_dialect: &str| {
        format!(
            r##"
openapi: {version}
info: {{ title: T, version: 1.0.0 }}
{document_dialect}
paths:
  /ping:
    get:
      operationId: ping
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema: {{ $ref: '#/components/schemas/S' }}
components:
  schemas:
    S:
      {schema_dialect}
      type: object
      required: [name]
      properties:
        name: {{ type: string }}
"##
        )
    };
    let document_dialect = format!("jsonSchemaDialect: {JSON_SCHEMA_2020_12}");
    let schema_dialect = format!("$schema: {JSON_SCHEMA_2020_12}");
    for version in ["3.1.0", "3.2.0"] {
        for (document, schema) in [
            (document_dialect.as_str(), ""),
            ("", schema_dialect.as_str()),
            (document_dialect.as_str(), schema_dialect.as_str()),
        ] {
            let report = generate(&spec(version, document, schema));
            assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
            assert!(report.diagnostics().is_empty(), "{report:#?}");
        }
    }
}

/// Every other dialect stays `E002` in both positions: the plain 2020-12 URI is accepted by its
/// exact spelling, and an earlier draft, or the same URI with a fragment or a trailing slash, is not
/// it.
#[test]
fn e002_a_json_schema_dialect_other_than_2020_12_is_still_rejected() {
    for dialect in [
        "https://json-schema.org/draft/2019-09/schema",
        "https://json-schema.org/draft/2020-12/schema#",
        "https://json-schema.org/draft/2020-12/schema/",
    ] {
        let at_root = format!(
            "openapi: 3.1.0\ninfo: {{ title: T, version: 1.0.0 }}\njsonSchemaDialect: {dialect}\npaths: {{}}\n"
        );
        let report = generate(&at_root);
        assert_eq!(
            report.outcome(),
            Outcome::Rejected,
            "{dialect}: {report:#?}"
        );
        assert!(
            has_code(&report, Code::UnsupportedDialect),
            "{dialect}: {report:#?}"
        );

        let on_schema = format!(
            "openapi: 3.1.0\ninfo: {{ title: T, version: 1.0.0 }}\npaths: {{}}\ncomponents:\n  schemas:\n    S:\n      $schema: '{dialect}'\n      type: string\n"
        );
        let report = generate(&on_schema);
        assert_eq!(
            report.outcome(),
            Outcome::Rejected,
            "{dialect}: {report:#?}"
        );
        assert!(
            has_code(&report, Code::UnsupportedDialect),
            "{dialect}: {report:#?}"
        );
    }
}

#[test]
fn oas32_query_method_operation_generates() {
    // The OpenAPI 3.2 fixed `QUERY` path-item method is fully supported: it lowers to an operation
    // and generates a client method like any other verb — no warning, no rejection.
    let spec = r##"
openapi: 3.2.0
info: { title: T, version: 1.0.0 }
paths:
  /search:
    query:
      operationId: searchItems
      responses:
        '200': { description: ok }
"##;
    let report = generate(spec);
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(
        !has_code(&report, Code::Oas32ConstructIgnored),
        "{report:#?}"
    );
}

#[test]
fn oas32_self_without_refs_generates_without_a_warning() {
    let spec = r##"
openapi: 3.2.0
$self: https://api.example.com/openapi.yaml
info: { title: T, version: 1.0.0 }
paths:
  /ping:
    get:
      operationId: ping
      responses:
        '200': { description: ok }
"##;
    let report = generate(spec);
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(
        !has_code(&report, Code::Oas32ConstructIgnored),
        "{report:#?}"
    );
}

#[test]
fn oas32_additional_operations_generate_custom_methods() {
    let spec = r##"
openapi: 3.2.0
info: { title: T, version: 1.0.0 }
paths:
  /pets:
    get:
      operationId: listPets
      responses:
        '200': { description: ok }
    additionalOperations:
      COPY:
        operationId: copyPets
        responses:
          '200': { description: ok }
"##;
    let (report, code) = generate_with_code(spec);
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(
        !has_code(&report, Code::Oas32ConstructIgnored),
        "{report:#?}"
    );
    assert!(code.contains("copy_pets"), "{code}");
    assert!(code.contains("b\"COPY\""), "{code}");
}

#[test]
fn operation_ids_and_path_parameter_bindings_are_validated() {
    let duplicate_id = r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /a:
    get: { operationId: same, responses: { '204': { description: ok } } }
  /b:
    get: { operationId: same, responses: { '204': { description: ok } } }
"##;
    let report = generate(duplicate_id);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(has_code(&report, Code::InvalidInput), "{report:#?}");

    let missing_path_parameter = r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /pets/{id}:
    get: { responses: { '204': { description: ok } } }
"##;
    let report = generate(missing_path_parameter);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(has_code(&report, Code::InvalidInput), "{report:#?}");
}

/// Each operation's `(path template, id)` as the emitted `operations` table lists them, sorted.
fn operation_table(code: &str) -> Vec<(String, String)> {
    let flat = code.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut entries: Vec<(String, String)> = flat
        .split("= Operation { id: \"")
        .skip(1)
        .filter_map(|entry| {
            let (id, rest) = entry.split_once('"')?;
            let (_, rest) = rest.split_once("path_template: \"")?;
            let (path, _) = rest.split_once('"')?;
            Some((path.to_owned(), id.to_owned()))
        })
        .collect();
    entries.sort();
    entries
}

/// A synthesized `operationId` is unique only by construction of the path it is synthesized from,
/// and casing, separators, empty segments and `by_{param}` all fold distinct templates onto one
/// spelling (#1343). Two operations whose ids the author never wrote are not a duplicate the author
/// can fix, so the spec generates: a declared id keeps its spelling, of two synthesized
/// contenders the one whose pointer sorts first keeps it, and the other takes a suffix seeded
/// from its own pointer, whichever order the spec lists the paths in.
#[test]
fn colliding_synthesized_operation_ids_are_disambiguated_not_rejected() {
    let get = |path: &str, operation_id: Option<&str>| {
        let parameters = if path.contains("{id}") {
            "parameters: [{ name: id, in: path, required: true, schema: { type: string } }], "
        } else {
            ""
        };
        let operation_id = operation_id.map_or(String::new(), |id| format!("operationId: {id}, "));
        format!(
            "  {path}:\n    get: {{ {operation_id}{parameters}responses: {{ '204': {{ description: ok }} }} }}\n"
        )
    };
    let document = |paths: &[String]| {
        format!(
            "openapi: 3.1.0\ninfo: {{ title: T, version: 1.0.0 }}\npaths:\n{}",
            paths.concat()
        )
    };
    // (keeps the spelling, is suffixed, the contested spelling); a declared id keeps it whether
    // its pointer sorts before (`/accounts`) or after (`/zzz`) the synthesized one's.
    for ((holder, holder_id), (loser, loser_id), bare) in [
        (("/users", None), ("/users/", None), "get_users"),
        (("/a-b", None), ("/a_b", None), "get_a_b"),
        (("/Users", None), ("/users", None), "get_users"),
        (
            ("/users/by_id", None),
            ("/users/{id}", None),
            "get_users_by_id",
        ),
        (
            ("/accounts", Some("get_users")),
            ("/users", None),
            "get_users",
        ),
        (("/zzz", Some("get_users")), ("/users", None), "get_users"),
    ] {
        let mut expected = None;
        for paths in [
            [get(holder, holder_id), get(loser, loser_id)],
            [get(loser, loser_id), get(holder, holder_id)],
        ] {
            let spec = document(&paths);
            let (report, code) = generate_with_code(&spec);
            assert_ne!(report.outcome(), Outcome::Rejected, "{spec}\n{report:#?}");
            let table = operation_table(&code);
            let id_of = |path: &str| {
                table
                    .iter()
                    .find(|(template, _)| template == path)
                    .map(|(_, id)| id.as_str())
            };
            assert_eq!(id_of(holder), Some(bare), "{spec}\n{table:?}");
            let suffix = id_of(loser)
                .and_then(|id| id.strip_prefix(bare))
                .and_then(|rest| rest.strip_prefix('_'));
            assert!(
                suffix.is_some_and(|suffix| suffix.len() == 8
                    && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())),
                "{spec}\n{table:?}"
            );
            // The same ids whichever order the spec lists the two paths in.
            match &expected {
                None => expected = Some(table),
                Some(expected) => assert_eq!(&table, expected, "{spec}"),
            }
        }
    }
}

#[test]
fn oas32_tag_hierarchy_is_validated_and_documented() {
    let valid = r##"
openapi: 3.2.0
info: { title: T, version: 1.0.0 }
tags:
  - { name: api, summary: Public API, kind: nav }
  - { name: pets, parent: api, summary: Pet calls }
paths:
  /pets:
    get:
      tags: [pets]
      responses:
        '200': { summary: Listed, description: all pets }
"##;
    let (report, code) = generate_with_code(valid);
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(code.contains("Public API"), "{code}");
    assert!(code.contains("Response `200`: Listed"), "{code}");

    let cycle = valid.replace(
        "{ name: api, summary: Public API, kind: nav }",
        "{ name: api, parent: pets, summary: Public API, kind: nav }",
    );
    let report = generate(&cycle);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert_eq!(
        invalid_input_at(&report),
        [
            ("/tags/0", "tag hierarchy containing `api` has a cycle"),
            ("/tags/1", "tag hierarchy containing `pets` has a cycle"),
        ],
        "{report:#?}"
    );

    let missing_parent = valid.replace("parent: api", "parent: animals");
    let report = generate(&missing_parent);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert_eq!(
        invalid_input_at(&report),
        [("/tags/1", "tag `pets` references missing parent `animals`")],
        "{report:#?}"
    );
}

/// Each `E011` in `report`, as its pointer and message, in report order.
fn invalid_input_at(report: &Report) -> Vec<(&str, &str)> {
    report
        .diagnostics()
        .iter()
        .filter(|d| d.code == Code::InvalidInput)
        .map(|d| (d.pointer.as_str(), d.message.as_str()))
        .collect()
}

/// An operation's `callbacks` describe calls the server makes, so they are acknowledged (`W002`)
/// at the `callbacks` member and the operation itself still generates.
#[test]
fn w002_operation_callbacks_are_acknowledged_at_the_member() {
    let (report, code) = generate_with_code(
        r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /subscribe:
    post:
      operationId: subscribe
      callbacks:
        onEvent:
          "{$request.body#/url}":
            post:
              responses:
                "204": { description: No Content }
      responses:
        "204": { description: No Content }
"##,
    );
    assert_eq!(report.outcome(), Outcome::Generated, "{report:#?}");
    let flows: Vec<&str> = report
        .diagnostics()
        .iter()
        .filter(|d| d.code == Code::ServerInitiatedFlowIgnored)
        .map(|d| d.pointer.as_str())
        .collect();
    assert_eq!(flows, ["/paths/~1subscribe/post/callbacks"], "{report:#?}");
    assert!(code.contains("fn subscribe"), "{code}");
}

#[test]
fn w002_server_initiated_flow_ignored_still_generates() {
    let report = generate(
        r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /ping:
    get:
      responses:
        "204": { description: No Content }
webhooks:
  newThing:
    post:
      responses:
        "200": { description: OK }
"##,
    );
    assert_eq!(report.outcome(), Outcome::Generated, "{report:#?}");
    assert!(has_code(&report, Code::ServerInitiatedFlowIgnored));
}

/// A webhook whose request and response bodies name a component the document never declares. A
/// webhook is acknowledged (`W002`) and never lowered for a client, so its schemas are never
/// resolved and the dangling reference is not `E004`: this is the "constructs never lowered for a
/// client, such as a webhook body, are unaffected" clause of `docs/support-matrix.md`'s References
/// section.
const W002_WEBHOOK_DANGLING_REF_SPEC: &str = r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /ping:
    get:
      responses:
        "204": { description: No Content }
webhooks:
  newThing:
    post:
      requestBody:
        content:
          application/json:
            schema: { $ref: "#/components/schemas/Missing" }
      responses:
        "200":
          description: OK
          content:
            application/json:
              schema: { $ref: "#/components/schemas/AlsoMissing" }
"##;

#[test]
fn w002_a_dangling_ref_in_a_webhook_body_is_not_e004() {
    let checked = check(W002_WEBHOOK_DANGLING_REF_SPEC);
    assert_eq!(checked.outcome(), Outcome::Clean, "{checked:#?}");

    let generated = generate(W002_WEBHOOK_DANGLING_REF_SPEC);
    assert_eq!(generated.outcome(), Outcome::Generated, "{generated:#?}");
    assert!(
        has_code(&generated, Code::ServerInitiatedFlowIgnored),
        "{generated:#?}"
    );
    assert!(!has_code(&generated, Code::UnresolvedRef), "{generated:#?}");
}

#[test]
fn path_item_ref_resolves_into_operations() {
    // A Path Item `$ref` resolves into the operations it holds, so the client has a method for
    // every operation the document describes.
    let (report, code) = generate_with_code(
        r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /pets:
    $ref: "#/components/pathItems/Pets"
components:
  pathItems:
    Pets:
      get:
        operationId: listPets
        responses:
          "204": { description: No Content }
"##,
    );
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(
        code.contains("list_pets"),
        "the referenced operation must be generated: {code}"
    );
}

// E016 case: path-item-ref-siblings
#[test]
fn e016_path_item_ref_with_a_structural_sibling() {
    // The specification leaves `$ref` plus adjacent fields undefined, so either guess would ship a
    // client calling a different set of endpoints than the document describes.
    let spec = r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /pets:
    $ref: "#/components/pathItems/Pets"
    post:
      operationId: createPet
      responses:
        "204": { description: No Content }
components:
  pathItems:
    Pets:
      get:
        operationId: listPets
        responses:
          "204": { description: No Content }
"##;
    let report = generate(spec);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(
        messages_for(&report, Code::SpecUndefinedBehavior)
            .iter()
            .any(|message| message
                .contains("a Path Item `$ref` declared alongside `post` has undefined behavior")),
        "{report:#?}"
    );
}

#[test]
fn path_item_ref_keeps_documentation_siblings() {
    // `summary`/`description` cannot change the wire, so they are allowed beside a `$ref` — and
    // "allowed" has to mean applied. A Path Item resolves to one generated construct per path, so
    // the reference site's documentation has a unique home and must reach the rustdoc. Each field
    // overrides independently: `summary` is declared here and wins, `description` is not and so
    // stays the referenced item's.
    let spec = r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /pets:
    $ref: "#/components/pathItems/Pets"
    summary: Everything about pets
components:
  pathItems:
    Pets:
      summary: Component-owned summary
      description: Component-owned description
      get:
        operationId: listPets
        responses:
          "204": { description: No Content }
"##;
    let (report, code) = generate_with_code(spec);
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(
        code.contains("Everything about pets"),
        "the reference site's `summary` never reached the generated docs:\n{code}"
    );
    assert!(
        !code.contains("Component-owned summary"),
        "the reference site's `summary` did not override the target's:\n{code}"
    );
    assert!(
        code.contains("Component-owned description"),
        "an undeclared `description` must stay the referenced item's:\n{code}"
    );
}

#[test]
fn path_item_ref_accepts_extension_siblings() {
    // Specification extensions cannot change the wire, and `Paths` and `Responses` skip `x-` keys
    // for the same reason, so an `x-` key beside a Path Item `$ref` is not a structural sibling.
    let spec = r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /pets:
    $ref: "#/components/pathItems/Pets"
    x-internal: true
    x-codeSamples: [{ lang: shell, source: "curl /pets" }]
components:
  pathItems:
    Pets:
      get:
        operationId: listPets
        responses:
          "204": { description: No Content }
"##;
    let (report, code) = generate_with_code(spec);
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(
        !has_code(&report, Code::SpecUndefinedBehavior),
        "{report:#?}"
    );
    assert!(
        code.contains("list_pets"),
        "the referenced Path Item's operation was not generated:\n{code}"
    );
}

#[test]
fn path_item_ref_with_extension_and_structural_siblings_names_only_the_structural_one() {
    // Skipping `x-` keys must not mask a structural sibling declared beside them.
    let spec = r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /pets:
    $ref: "#/components/pathItems/Pets"
    x-internal: true
    post:
      operationId: createPet
      responses:
        "204": { description: No Content }
components:
  pathItems:
    Pets:
      get:
        operationId: listPets
        responses:
          "204": { description: No Content }
"##;
    let report = generate(spec);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    let messages = messages_for(&report, Code::SpecUndefinedBehavior);
    assert!(
        messages.iter().any(|message| message
            .contains("a Path Item `$ref` declared alongside `post` has undefined behavior")),
        "{report:#?}"
    );
    assert!(
        messages
            .iter()
            .all(|message| !message.contains("x-internal")),
        "{report:#?}"
    );
}

// E004 case: declined-hop
#[test]
fn e004_a_chained_path_item_ref_is_rejected_at_the_path() {
    // One hop is what the specification requires and what spargen follows
    // (`path_item_ref_resolves_into_operations`); a Path Item `$ref` whose target is itself a
    // `$ref` is declined rather than followed without a cycle guard. Nothing reached this site
    // before, so the decision could change unseen.
    let spec = r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
servers: [{ url: "https://e.com" }]
paths:
  /u:
    $ref: "#/components/pathItems/A"
components:
  pathItems:
    A: { $ref: "#/components/pathItems/B" }
    B:
      get:
        operationId: getU
        responses:
          "204": { description: No Content }
"##;
    let report = generate(spec);
    let pointers = e004_pointers(&report, "a chained Path Item `$ref`");
    assert!(
        pointers.contains(&"/paths/~1u"),
        "E004 must point at the referencing path, not {pointers:?}"
    );
    assert!(
        messages_for(&report, Code::UnresolvedRef)
            .iter()
            .any(|m| m
                .contains("resolves to another Path Item `$ref`; chained Path Item references")),
        "{report:#?}"
    );
}

#[test]
fn info_contact_license_and_external_docs_reach_the_client_docs() {
    // All three were parsed away with no diagnostic and no rustdoc.
    let (report, code) = generate_with_code(
        r##"
openapi: 3.1.0
info:
  title: T
  version: 1.0.0
  contact: { name: API Team, email: api@example.com, url: "https://example.com/support" }
  license: { name: MIT, identifier: MIT }
externalDocs:
  description: Full guide
  url: "https://example.com/docs"
paths:
  /x:
    get:
      responses:
        "204": { description: No Content }
"##,
    );
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(code.contains("API Team"), "{code}");
    assert!(code.contains("License: MIT (MIT)"), "{code}");
    assert!(code.contains("https://example.com/docs"), "{code}");
}

#[test]
fn path_item_summary_and_description_reach_operation_rustdoc() {
    // A Path Item's `summary`/`description` apply to every operation on the path. They were parsed
    // only when a `$ref` was present, and then discarded, so the matrix's claim that they become
    // rustdoc never held.
    let (report, code) = generate_with_code(
        r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /pets:
    summary: Everything about pets.
    description: Shared across both operations on this path.
    get:
      operationId: listPets
      description: List them.
      responses:
        "204": { description: No Content }
    delete:
      operationId: purgePets
      responses:
        "204": { description: No Content }
"##,
    );
    assert_ne!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(
        code.contains("Everything about pets."),
        "path-item summary must reach rustdoc: {code}"
    );
    // Both operations carry it. (The count is doubled by the blocking facade, which mirrors every
    // method's rustdoc, so this asserts the floor rather than an exact number.)
    assert!(
        code.matches("Shared across both operations on this path.")
            .count()
            >= 2,
        "the path item's description belongs on every operation of the path: {code}"
    );
    // The operation's own documentation is not displaced by it.
    assert!(code.contains("List them."), "{code}");
}

// --- additionalOperations method tokens -----------------------------------------------------
//
// The official document schema pins these keys to an RFC 9110 token and forbids restating a fixed
// field. It once validated the *root* document only, so a Path Item reached by `$ref` into another
// file never met it; both fixtures below route through a sub-file — the path that was once
// unguarded, and on which a non-token key reached codegen and was emitted as
// `Method::from_bytes(..).expect(..)`, panicking inside the consumer's client at request time.
// The token rule is now the schema's, applied to the sub-file (#234); the case-insensitive
// fixed-field rule is spargen's own, since the schema names the fixed fields in upper case only.

/// The root both fixtures below share: one Path Item, a `$ref` into `sub.yaml`.
const ADDITIONAL_OPERATIONS_ROOT: &str = r##"
openapi: 3.2.0
info: { title: T, version: 1.0.0 }
paths:
  /x:
    $ref: './sub.yaml#/item'
"##;

#[test]
fn e011_additional_operations_method_must_be_an_http_token() {
    let (report, _, _) = generate_and_check_files(&[
        ("openapi.yaml", ADDITIONAL_OPERATIONS_ROOT),
        (
            "sub.yaml",
            r##"
item:
  additionalOperations:
    "pu rge":
      operationId: purgeIt
      responses:
        '204': { description: ok }
"##,
        ),
    ]);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    // The metaschema reports a key its `propertyNames` pattern refuses at the map holding it.
    let [(pointer, message)] = invalid_input_at(&report)[..] else {
        panic!("one E011: {report:#?}");
    };
    assert_eq!(pointer, "/item/additionalOperations", "{report:#?}");
    assert!(message.contains("\"pu rge\" does not match"), "{message}");
}

#[test]
fn e011_additional_operations_method_must_not_restate_a_fixed_field_method() {
    // Compared case-insensitively: `Get` is strictly a distinct RFC 9110 token, but no server
    // implements it and generating a second method shadowing `get` is worse than refusing.
    let (report, _, _) = generate_and_check_files(&[
        ("openapi.yaml", ADDITIONAL_OPERATIONS_ROOT),
        (
            "sub.yaml",
            r##"
item:
  additionalOperations:
    Get:
      operationId: getIt
      responses:
        '204': { description: ok }
"##,
        ),
    ]);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    let [(pointer, _)] = invalid_input_at(&report)[..] else {
        panic!("one E011: {report:#?}");
    };
    assert_eq!(pointer, "/item/additionalOperations/Get", "{report:#?}");
}

/// Only the vendored 3.1 schema keeps the 3.2 Path Item fields out of a 3.1 document (the parser
/// reads them for every version), so this pins that rejection and its message naming the field and
/// the version that introduces it.
#[test]
fn e011_an_oas31_path_item_with_query_is_rejected_as_needing_oas32() {
    let spec = r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /search:
    query:
      operationId: searchItems
      responses:
        '200': { description: ok }
"##;
    let report = generate(spec);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert_eq!(
        invalid_input_at(&report),
        [(
            "/paths/~1search",
            "OpenAPI structure violation: Unevaluated properties are not allowed ('query' was \
             unexpected); `query` is an OpenAPI 3.2 Path Item field, and this document declares \
             3.1"
        )],
        "{report:#?}"
    );
}

#[test]
fn e011_an_oas31_path_item_with_additional_operations_is_rejected_as_needing_oas32() {
    let spec = r##"
openapi: 3.1.0
info: { title: T, version: 1.0.0 }
paths:
  /pets:
    get:
      operationId: listPets
      responses:
        '200': { description: ok }
    additionalOperations:
      COPY:
        operationId: copyPets
        responses:
          '200': { description: ok }
"##;
    let report = generate(spec);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert_eq!(
        invalid_input_at(&report),
        [(
            "/paths/~1pets",
            "OpenAPI structure violation: Unevaluated properties are not allowed \
             ('additionalOperations' was unexpected); `additionalOperations` is an OpenAPI 3.2 \
             Path Item field, and this document declares 3.1"
        )],
        "{report:#?}"
    );
}

/// A document with no `openapi` field is validated against the 3.1 schema, and the message says
/// so rather than claiming a declaration the document does not make.
#[test]
fn e011_a_path_item_with_query_in_a_document_declaring_no_version_names_no_declaration() {
    let spec = r##"
info: { title: T, version: 1.0.0 }
paths:
  /search:
    query:
      operationId: searchItems
      responses:
        '200': { description: ok }
"##;
    let report = generate(spec);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    let path_item: Vec<_> = invalid_input_at(&report)
        .into_iter()
        .filter(|(pointer, _)| *pointer == "/paths/~1search")
        .collect();
    assert_eq!(
        path_item,
        [(
            "/paths/~1search",
            "OpenAPI structure violation: Unevaluated properties are not allowed ('query' was \
             unexpected); `query` is an OpenAPI 3.2 Path Item field, and this document declares \
             no `openapi` version, so it is validated as 3.1"
        )],
        "{report:#?}"
    );
}

/// A document whose `openapi` field is present but not a string (YAML reads `3.1` as a number) is
/// validated against the 3.1 schema too, and the message names the field as present, beside the
/// `E011` its type gets, rather than claiming the document declares no version.
#[test]
fn e011_a_path_item_with_query_in_a_document_with_a_numeric_version_names_the_field() {
    let spec = r##"
openapi: 3.1
info: { title: T, version: 1.0.0 }
paths:
  /search:
    query:
      operationId: searchItems
      responses:
        '200': { description: ok }
"##;
    let report = generate(spec);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    let errors = invalid_input_at(&report);
    assert!(
        errors.iter().any(|(pointer, _)| *pointer == "/openapi"),
        "{report:#?}"
    );
    let path_item: Vec<_> = errors
        .into_iter()
        .filter(|(pointer, _)| *pointer == "/paths/~1search")
        .collect();
    assert_eq!(
        path_item,
        [(
            "/paths/~1search",
            "OpenAPI structure violation: Unevaluated properties are not allowed ('query' was \
             unexpected); `query` is an OpenAPI 3.2 Path Item field, and this document's \
             `openapi` field is not a string, so it is validated as 3.1"
        )],
        "{report:#?}"
    );
}

/// A Path Item in another file is held to the root's 3.1 schema, and is told the same.
#[test]
fn e011_an_oas31_path_item_reached_by_ref_with_both_oas32_fields_names_both() {
    let (report, _, _) = generate_and_check_files(&[
        (
            "openapi.yaml",
            &ADDITIONAL_OPERATIONS_ROOT.replace("openapi: 3.2.0", "openapi: 3.1.0"),
        ),
        (
            "sub.yaml",
            r##"
item:
  query:
    operationId: searchItems
    responses:
      '200': { description: ok }
  additionalOperations:
    COPY:
      operationId: copyIt
      responses:
        '204': { description: ok }
"##,
        ),
    ]);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    let [(pointer, message)] = invalid_input_at(&report)[..] else {
        panic!("one E011: {report:#?}");
    };
    assert_eq!(pointer, "/item", "{report:#?}");
    assert!(
        message.contains(
            "; `additionalOperations` and `query` are OpenAPI 3.2 Path Item fields, and this \
             document declares 3.1 (reached through `$ref: ./sub.yaml#/item`"
        ),
        "{message}"
    );
}

/// A root document whose Responses map carries `entries` verbatim, written inline: the twin of a
/// [`generate_and_check_refd_path_item`] fixture, so the two placements can be compared.
fn inline_spec_with_response_entries(entries: &str) -> String {
    format!(
        "openapi: 3.1.0\ninfo: {{ title: T, version: 1.0.0 }}\nservers: [{{ url: 'https://e.com' }}]\npaths:\n  /pet:\n    get:\n      operationId: getPet\n      responses:\n        '200': {{ description: ok }}\n{entries}"
    )
}

/// A specification extension is skipped whatever its value is, **inline and behind a `$ref`**.
///
/// `specification-extensions` is `^x-: true` in both vendored schemas — *any* value — so an `x-`
/// entry under `responses` is not a Response and its contents are not spargen's business. Before
/// the skip, a scalar-, array- or null-valued extension was parsed as a Response and rejected with
/// `E011: expected an object`, **inline as well as behind a `$ref`**, so this is a relaxation for
/// documents that pass today and not only a consequence of the new grammar check.
///
/// This is the fixture that pins the skip's *scope*. Narrowing it to object-valued extensions —
/// the shape that already passed before this change — reverts all four relaxations and is
/// otherwise invisible to the workspace; that mutation reds exactly here.
#[test]
fn a_specification_extension_is_skipped_whatever_its_value_shape() {
    for value in [
        "hello",
        "[1, 2]",
        "null",
        "42",
        "true",
        "{ note: an object, which already passed }",
    ] {
        let refd = format!(
            "get:\n  operationId: getPet\n  responses:\n    '200': {{ description: ok }}\n    x-note: {value}\n"
        );
        let (generated, checked) = generate_and_check_refd_path_item(&refd);
        assert_eq!(
            generated.outcome(),
            Outcome::Generated,
            "`x-note: {value}` behind a $ref: {generated:#?}"
        );
        assert!(
            generated.diagnostics().is_empty(),
            "`x-note: {value}` behind a $ref: {generated:#?}"
        );
        assert_eq!(
            checked.outcome(),
            Outcome::Clean,
            "`x-note: {value}` behind a $ref: {checked:#?}"
        );

        let inline = inline_spec_with_response_entries(&format!("        x-note: {value}\n"));
        let generated = generate(&inline);
        let checked = check(&inline);
        assert_eq!(
            generated.outcome(),
            Outcome::Generated,
            "`x-note: {value}` inline: {generated:#?}"
        );
        assert!(
            generated.diagnostics().is_empty(),
            "`x-note: {value}` inline: {generated:#?}"
        );
        assert_eq!(
            checked.outcome(),
            Outcome::Clean,
            "`x-note: {value}` inline: {checked:#?}"
        );
    }
}

/// The skip is `^x-`, exactly as the metaschema spells it — case-sensitively. `X-note` is not a
/// specification extension: `unevaluatedProperties: false` rejects it inline and behind a `$ref`
/// alike, under `E011`, so the verdict does not depend on placement.
#[test]
fn an_uppercase_extension_key_is_not_a_specification_extension() {
    let (generated, _) = generate_and_check_refd_path_item(
        "get:\n  operationId: getPet\n  responses:\n    '200': { description: ok }\n    X-note: { description: not an extension }\n",
    );
    let inline =
        inline_spec_with_response_entries("        X-note: { description: not an extension }\n");
    // `unevaluatedProperties` reports the unexpected key at the Responses Object holding it.
    for (report, at) in [
        (&generated, "/get/responses"),
        (&generate(&inline), "/paths/~1pet/get/responses"),
    ] {
        assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
        let [(pointer, message)] = invalid_input_at(report)[..] else {
            panic!("one E011: {report:#?}");
        };
        assert_eq!(pointer, at, "{report:#?}");
        assert!(message.contains("('X-note' was unexpected)"), "{message}");
    }
}

/// Skipping an extension means not resolving a `$ref` inside one either. A dangling *pointer* ref
/// in arbitrary user data no longer raises `E004`, which is correct: `^x-: true` admits any value,
/// so the object is not a Reference Object and never was one — the old diagnostic was spurious.
#[test]
fn a_dangling_pointer_ref_inside_an_extension_is_not_resolved() {
    let (generated, _) = generate_and_check_refd_path_item(
        "get:\n  operationId: getPet\n  responses:\n    '200': { description: ok }\n    x-note: { $ref: '#/does/not/exist' }\n",
    );
    let inline =
        inline_spec_with_response_entries("        x-note: { $ref: '#/does/not/exist' }\n");
    for report in [&generated, &generate(&inline)] {
        assert!(report.outcome().is_success(), "{report:#?}");
        assert!(!has_code(report, Code::UnresolvedRef), "{report:#?}");
        assert!(!has_code(report, Code::InvalidInput), "{report:#?}");
    }
}

/// A dangling **file** ref in the same position reaches the same verdict as the pointer ref above
/// (#239). It once rejected with `E011` "failed to read", because the bundle loader read every
/// `$ref` target before anything parsed a Responses key, so the skip never got a say; the loader
/// now stops at specification extensions itself.
#[test]
fn a_dangling_file_ref_inside_an_extension_is_not_read_like_a_pointer_ref() {
    let (generated, _) = generate_and_check_refd_path_item(
        "get:\n  operationId: getPet\n  responses:\n    '200': { description: ok }\n    x-note: { $ref: 'nowhere.yaml' }\n",
    );
    let inline = inline_spec_with_response_entries("        x-note: { $ref: 'nowhere.yaml' }\n");
    for report in [&generated, &generate(&inline)] {
        assert!(report.outcome().is_success(), "{report:#?}");
        assert!(!has_code(report, Code::InvalidInput), "{report:#?}");
    }
}

/// The loader's stop is not confined to `responses`: an extension on any object whose keys are
/// fixed fields is author data wherever it sits, so no file it names is read. That includes the
/// Paths Object, whose other keys all start with `/` (#370).
#[test]
fn a_dangling_file_ref_is_not_read_in_any_extension_position() {
    let dangling = "{ $ref: 'nowhere.yaml' }";
    let head =
        "openapi: 3.1.0\ninfo: { title: T, version: 1.0.0 }\nservers: [{ url: 'https://e.com' }]\n";
    let schema = "content:\n            application/json:\n              schema:\n                type: string\n";
    // (the position, the document)
    let cases = [
        (
            "the document root",
            format!("{head}x-note: {dangling}\npaths: {{}}\n"),
        ),
        (
            "the Info Object",
            format!(
                "openapi: 3.1.0\ninfo: {{ title: T, version: 1.0.0, x-note: {dangling} }}\nservers: [{{ url: 'https://e.com' }}]\npaths: {{}}\n"
            ),
        ),
        (
            "the Paths Object",
            format!("{head}paths:\n  x-note: {dangling}\n"),
        ),
        (
            "a Path Item",
            format!(
                "{head}paths:\n  /pet:\n    x-note: {dangling}\n    get:\n      operationId: getPet\n      responses:\n        '200': {{ description: ok }}\n"
            ),
        ),
        (
            "an Operation",
            format!(
                "{head}paths:\n  /pet:\n    get:\n      operationId: getPet\n      x-note: {dangling}\n      responses:\n        '200': {{ description: ok }}\n"
            ),
        ),
        (
            "a Response",
            format!(
                "{head}paths:\n  /pet:\n    get:\n      operationId: getPet\n      responses:\n        '200':\n          description: ok\n          x-note: {dangling}\n"
            ),
        ),
        (
            "a Schema",
            format!(
                "{head}paths:\n  /pet:\n    get:\n      operationId: getPet\n      responses:\n        '200':\n          description: ok\n          {schema}                x-note: {dangling}\n"
            ),
        ),
        (
            "the Components Object",
            format!("{head}paths: {{}}\ncomponents:\n  x-note: {dangling}\n"),
        ),
    ];
    for (position, spec) in &cases {
        let report = generate(spec);
        assert!(report.outcome().is_success(), "{position}: {report:#?}");
        assert!(
            !has_code(&report, Code::InvalidInput),
            "{position}: {report:#?}"
        );
    }
}

/// A root document with one real operation, `getPet`, and `entries` appended under `paths`.
fn spec_with_paths_entries(entries: &str) -> String {
    format!(
        "openapi: 3.1.0\ninfo: {{ title: T, version: 1.0.0 }}\nservers: [{{ url: 'https://e.com' }}]\npaths:\n  /pet:\n    get:\n      operationId: getPet\n      responses:\n        '200': {{ description: ok }}\n{entries}"
    )
}

/// The Paths Object is `patternProperties: { "^/": path-item }` plus `specification-extensions`
/// (`^x-: true`) in both vendored schemas, so an `x-` key there is author data, never a path item
/// (#370). `parse_paths` once handed it to `parse_path_item`, whatever its value: a scalar was
/// rejected with `E011: expected an object`, a dangling pointer `$ref` with `E004`, and an
/// operation-shaped value, inline or through a `$ref` that resolves, became an operation of the
/// generated client. Each of those documents is valid, and each now generates the one real
/// operation and nothing else, with no diagnostic.
#[test]
fn a_paths_object_extension_is_not_a_path_item_whatever_its_value_shape() {
    const GHOST: &str = "get: { operationId: ghost, responses: { '200': { description: ok } } }";
    for (value, rest) in [
        ("hello", ""),
        ("[1, 2]", ""),
        ("null", ""),
        ("42", ""),
        ("{ $ref: '#/nope' }", ""),
        (format!("{{ {GHOST} }}").as_str(), ""),
        (
            "{ $ref: '#/components/pathItems/Ghost' }",
            format!("components:\n  pathItems:\n    Ghost: {{ {GHOST} }}\n").as_str(),
        ),
    ] {
        let spec = spec_with_paths_entries(&format!("  x-note: {value}\n{rest}"));
        let (generated, code) = generate_with_code(&spec);
        let checked = check(&spec);
        assert_eq!(
            generated.outcome(),
            Outcome::Generated,
            "`x-note: {value}`: {generated:#?}"
        );
        assert!(
            generated.diagnostics().is_empty(),
            "`x-note: {value}`: {generated:#?}"
        );
        assert_eq!(
            checked.outcome(),
            Outcome::Clean,
            "`x-note: {value}`: {checked:#?}"
        );
        assert!(code.contains("fn get_pet"), "`x-note: {value}`");
        assert!(!code.contains("ghost"), "`x-note: {value}`: {code}");
    }
}

/// The loader stops at a Paths Object extension as the parser does (#370), so a file ref there
/// is never read: a missing target is not the loader's `E011` "failed to read", and a present one
/// contributes no operation.
#[test]
fn a_file_ref_under_a_paths_object_extension_is_not_read() {
    const ITEM: &str = "get:\n  operationId: ghost\n  responses:\n    '200': { description: ok }\n";
    let spec = spec_with_paths_entries("  x-note: { $ref: 'item.yaml' }\n");
    for files in [
        &[("openapi.yaml", spec.as_str()), ("item.yaml", ITEM)][..],
        &[("openapi.yaml", spec.as_str())][..],
    ] {
        let (generated, checked, code) = generate_and_check_files(files);
        assert_eq!(generated.outcome(), Outcome::Generated, "{generated:#?}");
        assert!(generated.diagnostics().is_empty(), "{generated:#?}");
        assert_eq!(checked.outcome(), Outcome::Clean, "{checked:#?}");
        assert!(code.contains("fn get_pet"));
        assert!(!code.contains("ghost"), "{code}");
    }
}

/// The skip is `^x-`, exactly as the metaschema spells it — case-sensitively. `X-note` under
/// `paths` is neither an extension nor a path (`unevaluatedProperties: false`), so it is rejected
/// under `E011` rather than skipped or read as a path item.
#[test]
fn an_uppercase_paths_object_key_is_not_a_specification_extension() {
    let spec = spec_with_paths_entries(
        "  X-note: { get: { operationId: ghost, responses: { '200': { description: ok } } } }\n",
    );
    let report = generate(&spec);
    assert_eq!(report.outcome(), Outcome::Rejected, "{report:#?}");
    assert!(has_code(&report, Code::InvalidInput), "{report:#?}");
}

/// A root document whose `200` body is `$ref: '{target}'`, with `rest` appended at the top level.
fn root_with_body_ref(target: &str, rest: &str) -> String {
    format!(
        "openapi: 3.1.0\ninfo: {{ title: T, version: 1.0.0 }}\nservers: [{{ url: 'https://e.com' }}]\npaths:\n  /pet:\n    get:\n      operationId: getPet\n      responses:\n        '200':\n          description: ok\n          content:\n            application/json:\n              schema: {{ $ref: '{target}' }}\n{rest}"
    )
}

/// The stop has one exception, and it is what keeps it sound: a reference *into* an extension
/// (`#/x-defs/Pet`) makes that value part of the description, interpreted as whatever its site
/// expects, so the files its own references name are read — in the root document and in a
/// sub-file alike. A pet file that exists generates the client; one that does not rejects with the
/// loader's `E011`, exactly as it would outside an extension.
#[test]
fn a_file_ref_inside_an_extension_a_reference_addresses_is_still_read() {
    const PET: &str =
        "type: object\nrequired: [petName]\nproperties:\n  petName: { type: string }\n";
    let in_root = root_with_body_ref("#/x-defs/Pet", "x-defs:\n  Pet: { $ref: 'pet.yaml' }\n");
    let in_lib = root_with_body_ref("lib.yaml#/x-defs/Pet", "");
    let lib = "x-defs:\n  Pet: { $ref: 'pet.yaml' }\n";
    for (placement, files) in [
        ("in the root", vec![("openapi.yaml", in_root.as_str())]),
        (
            "in a sub-file",
            vec![("openapi.yaml", in_lib.as_str()), ("lib.yaml", lib)],
        ),
    ] {
        let mut present = files.clone();
        present.push(("pet.yaml", PET));
        let (generated, checked, code) = generate_and_check_files(&present);
        assert_eq!(
            generated.outcome(),
            Outcome::Generated,
            "{placement}: {generated:#?}"
        );
        assert_eq!(
            checked.outcome(),
            Outcome::Clean,
            "{placement}: {checked:#?}"
        );
        assert!(
            code.contains("pet_name"),
            "{placement}: the pet file's schema reaches the client"
        );

        let (report, _, _) = generate_and_check_files(&files);
        assert_eq!(
            report.outcome(),
            Outcome::Rejected,
            "{placement}: {report:#?}"
        );
        assert!(
            messages_for(&report, Code::InvalidInput)
                .iter()
                .any(|message| message.contains("failed to read") && message.contains("pet.yaml")),
            "{placement}: {report:#?}"
        );
    }
}

/// `x-` is an extension only where keys are fixed fields. Where they are names the author chose —
/// a response header, a schema property, a component — `x-rate-limit` is an entry like any other,
/// and the file its `$ref` names is read: the dangling spelling of each rejects with `E011`.
#[test]
fn a_file_ref_under_an_x_named_entry_is_still_read() {
    let header = "openapi: 3.1.0\ninfo: { title: T, version: 1.0.0 }\nservers: [{ url: 'https://e.com' }]\npaths:\n  /pet:\n    get:\n      operationId: getPet\n      responses:\n        '200':\n          description: ok\n          headers:\n            x-rate-limit: { $ref: 'part.yaml' }\n";
    let property = root_with_body_ref(
        "#/components/schemas/Pet",
        "components:\n  schemas:\n    Pet:\n      type: object\n      properties:\n        x-owner: { $ref: 'part.yaml' }\n",
    );
    let component = root_with_body_ref(
        "#/components/schemas/x-pet",
        "components:\n  schemas:\n    x-pet: { $ref: 'part.yaml' }\n",
    );
    for (entry, spec, part) in [
        ("a response header", header, "schema: { type: integer }\n"),
        ("a schema property", property.as_str(), "type: string\n"),
        ("a component", component.as_str(), "type: string\n"),
    ] {
        let (generated, checked, _) =
            generate_and_check_files(&[("openapi.yaml", spec), ("part.yaml", part)]);
        assert_eq!(
            generated.outcome(),
            Outcome::Generated,
            "{entry}: {generated:#?}"
        );
        assert!(checked.outcome().is_success(), "{entry}: {checked:#?}");

        let (report, _, _) = generate_and_check_files(&[("openapi.yaml", spec)]);
        assert_eq!(report.outcome(), Outcome::Rejected, "{entry}: {report:#?}");
        assert!(
            messages_for(&report, Code::InvalidInput)
                .iter()
                .any(|message| message.contains("failed to read") && message.contains("part.yaml")),
            "{entry}: {report:#?}"
        );
    }
}
