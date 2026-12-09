use super::*;

/// `spargen explain E023` prints `Code::RuntimeDependencyContract`'s explain body verbatim, and
/// that body specifies workspace-dependency inheritance as an algorithm. This test pins the body
/// byte for byte; `diag/code/tests.rs` holds the support matrix's `E023` row to it and records the
/// fixtures behind its consumer-obligation clauses in `EXPLAIN_CLAUSES_OWNED_ELSEWHERE`.
///
/// Every clause of the body which states what the resolver does is asserted here, exactly once,
/// against the fixture in this module that makes it true, named in the comment beside it. Every
/// other clause (advice, how the crate is built, a rationale, what Cargo and rustc do afterwards)
/// is listed by `unasserted` with the reason nothing here observes it. The coverage check claims
/// the body byte by byte: every `promises` and `unasserted` entry marks the one span it matches,
/// and outside those spans only punctuation and the connectives in `CONNECTIVES` may stand, so a
/// sentence added to the body fails until its author cites a fixture or classifies it (#209).
/// Review, not this test, judges a classification and the choice among connectives.
///
/// The equality assertion against `runtime_contract_e023_explain.txt` implies every clause
/// assertion; the clause assertions exist for their failure message, which names the promise that
/// broke and the fixture meant to keep it. Equality catches drift between the two copies and
/// nothing else. A clause that legitimately occurs twice is lengthened until it occurs once, not
/// dropped. None of this makes the body true: a false clause stays false with every guard green
/// (#171).
#[test]
fn the_e023_explain_text_states_the_inheritance_rules_this_module_enforces() {
    let explain = Code::RuntimeDependencyContract.explain();
    // The expected body lives in its own file, so an edit to `code.rs` must be re-typed in a
    // second file that no find-and-replace over this module reaches. It sits under `src/` so it
    // ships in the published crate and this test compiles there;
    // `every_included_file_ships_in_the_published_crate` in `tests/layering/packaging.rs` holds it
    // in the package. The file carries a trailing newline; the explain body does not.
    let expected = include_str!("../../runtime_contract_e023_explain.txt").trim_end_matches('\n');

    // Each fixture a clause names must be a `#[test]` in this module (`TEST_SOURCES`), through the
    // predicate `diag/code.rs`'s `EXPLAIN_CLAUSES_OWNED_ELSEWHERE` check shares. That catches a
    // rename or a typo, not a citation of a test unrelated to its clause (#137).

    // Every span of the body some entry below claims, for the coverage check at the end.
    let mut claimed: Vec<&str> = Vec::new();
    // Exactly once, not merely present: an assertion whose text also occurs earlier or later
    // matches the wrong sentence and leaves the one it was written for unpinned.
    // `[workspace.dependencies]` appears twice in this body, so a presence check on the opening
    // clause below would read as covered while pinning neither occurrence. The same holds for
    // an `unasserted` entry, which would otherwise exempt the wrong occurrence.
    let occurs_once = |clause: &str| {
        let occurrences = explain.matches(clause).count();
        // The body is deliberately not printed here, for the same reason the equality
        // assertion below avoids `assert_eq!`: handing a maintainer the new text beside a
        // failure is handing them the paste that makes the failure go away. Naming the clause
        // and its count is enough to find it.
        assert!(
            occurrences == 1,
            "`spargen explain E023` says {clause:?} {occurrences} times, expected exactly once"
        );
    };

    // Why a clause of the body is not asserted. A variant is required rather than a free-form
    // comment so that exempting a clause is a stated decision a reviewer can dispute.
    #[derive(Debug)]
    enum Unasserted {
        /// Tells the consumer what to do; nothing here observes whether they do it.
        Advice,
        /// Describes how the generated module is built, not what the audit does.
        Build,
        /// Says why a rule exists, not what the rule is.
        Rationale,
        /// Restates what Cargo or rustc does, which this module does not run.
        Toolchain,
    }
    let mut unasserted = |clause: &'static str, why: Unasserted| {
        occurs_once(clause);
        assert!(
            !clause.trim().is_empty(),
            "an empty `unasserted` entry ({why:?})"
        );
        claimed.push(clause);
    };

    unasserted("The generated module is freestanding", Unasserted::Build);
    unasserted(
        "enable only the capabilities the diagnostic names",
        Unasserted::Advice,
    );
    unasserted("as Cargo does", Unasserted::Toolchain);
    // #1530: pinned against Cargo itself, on the Cargo that runs it, by
    // `workspace_inheritance_audit_agrees_with_cargo` in `tests/e2e/manifest_audit.rs`.
    unasserted(
        "Cargo ignores that member `false` below edition 2024, refuses it on edition 2024 below \
         Cargo 1.99, and honours it from Cargo 1.99",
        Unasserted::Toolchain,
    );
    unasserted(
        "because an unrelated broken `Cargo.toml` above the project can be that file",
        Unasserted::Rationale,
    );
    unasserted(
        "because a published package's users resolve its requirements and not this lockfile",
        Unasserted::Rationale,
    );
    unasserted(
        "Cargo resolves the declared range; Rust compilation then verifies the selected crates \
         expose the APIs and traits used by the generated client",
        Unasserted::Toolchain,
    );

    let mut promises = |clause: &'static str, pinned_by: &[&str]| {
        occurs_once(clause);
        claimed.push(clause);
        assert!(!pinned_by.is_empty(), "no fixture cited for {clause:?}");
        for fixture in pinned_by {
            assert!(
                is_test_fn(fixture),
                "the clause {clause:?} names `{fixture}` as the fixture that makes it true, \
                 and no `#[test]` of that name exists in this module"
            );
        }
    };

    // How the requirement set is arrived at, and where it is enforced. The proc-macro half of
    // "where it runs" is covered by `macro_manifest_audit_derives_only_capabilities_referenced_by_the_api`
    // in `tests/e2e.rs`, which is outside this file and so cannot be cited below.
    promises(
        "Spargen derives the exact requirement set after lowering and audits Cargo.toml during \
         build.rs and proc-macro generation",
        &[
            "conditional_dependencies_and_features_are_required_only_when_used",
            "the_time_requirement_never_asks_for_serde",
        ],
    );

    // What the requirement set is: exactly what the API references, so a construct the API
    // does not use asks for nothing, and one it does use asks for its crate and feature.
    promises(
        "its consuming Cargo package must declare the crates and dependency features \
         referenced by that specific API",
        &["conditional_dependencies_and_features_are_required_only_when_used"],
    );

    // The two version and feature rules the audit rejects a violation of. The first fixture
    // accepts each floor, a higher compatible caret, and `=` at or above the floor on that line,
    // and refuses a range reaching the next incompatible release; the second rejects a
    // requirement admitting a release below it; the third audits a manifest pinning `=floor`.
    promises(
        "Use the documented tested lower bounds (or a higher semver-compatible caret floor, or an \
         exact `=x.y.z` requirement at or above the floor on the same semver-compatible line)",
        &[
            "exact_floors_and_higher_compatible_caret_requirements_are_supported",
            "a_requirement_that_admits_a_version_below_the_floor_is_rejected",
            "an_exact_requirement_at_the_floor_passes_the_audit",
        ],
    );
    promises(
        "keep reqwest default features disabled",
        &["reqwest_defaults_and_blocking_wiring_are_part_of_the_contract"],
    );

    // The sentence every clause below qualifies, and the one this test exists to pin: a member
    // declaring nothing but `workspace = true` resolves against the root's table.
    promises(
        "A dependency declared `workspace = true` is followed to the workspace root's \
         `[workspace.dependencies]`",
        &["workspace_inheritance_uses_the_workspace_version_and_features"],
    );

    // Which side decides default features, in both directions. Asserting the rule rather than
    // the bare words `default-features` is what makes a negation of it fail here.
    let both_directions: &[&str] = &[
        "a_member_default_features_false_cannot_turn_off_defaults_the_root_leaves_on",
        "a_member_default_features_true_turns_on_defaults_the_root_turned_off",
    ];
    promises(
        "default features on when the root leaves them on or the member sets \
         `default-features = true`",
        both_directions,
    );
    promises(
        "a member's `default-features = false` does not satisfy the audit when the root leaves \
         defaults on",
        &[
            "a_member_default_features_false_cannot_turn_off_defaults_the_root_leaves_on",
            "an_edition_2024_member_default_features_false_still_leaves_the_root_to_disable_defaults",
        ],
    );
    // #1530: the audit reads no Cargo version, and the edition-2024 fixture is the layout whose
    // Cargo verdict changed at 1.99. What each Cargo does with it is pinned against Cargo itself
    // by `workspace_inheritance_audit_agrees_with_cargo` in `tests/e2e/manifest_audit.rs`.
    promises(
        "the verdict is the same on every Cargo",
        &["an_edition_2024_member_default_features_false_still_leaves_the_root_to_disable_defaults"],
    );
    // The layout that rule leaves a consumer. The `unset` half is the core workspace layout
    // itself: its root disables `reqwest`'s defaults and its member declares only
    // `reqwest.workspace = true`, and it must audit clean.
    promises(
        "disable them in `[workspace.dependencies]` and leave the member's `default-features` \
         unset or `false`",
        &[
            "a_member_default_features_false_keeps_the_defaults_the_root_turned_off",
            "workspace_inheritance_uses_the_workspace_version_and_features",
        ],
    );

    // The outcomes a *found* root has, and the promise that the diagnostic tells them apart
    // instead of reporting the crate as missing. Each fixture below observes one of them, and
    // the clause says only what the resolver does: `check_declaration` renders
    // `WorkspaceOrigin::Resolved` as "declares no `x` there" and `Unreadable` as "could not be
    // read", so a found root's two failures are distinguished.
    let unresolved_outcomes: &[&str] = &[
        "an_unresolvable_inheritance_says_where_the_lookup_went",
        "a_workspace_root_that_cannot_be_read_is_not_reported_as_missing",
        "a_package_workspace_naming_a_directory_without_a_manifest_is_a_workspace_read_failure",
        "a_self_rooted_manifest_names_an_absolute_path_when_an_entry_is_missing",
    ];
    promises(
        "when a root is found but cannot be read, or declares no such entry",
        unresolved_outcomes,
    );
    promises(
        "the diagnostic says which of those happened rather than reporting the crate as missing",
        unresolved_outcomes,
    );

    // The no-root-found outcome. `workspace_root` keeps the *first* unparseable candidate the
    // walk met, but nothing established it was the root — it may be a sibling crate or a stray
    // file far above the project — so `check_declaration` reports not-found first and renders
    // that candidate only as a conditional hint, never as "its workspace manifest" (#171).
    // Each clause below is observed by the fixtures it cites: not-found with no candidate at
    // all, not-found with one, and nearest-over-far with two.
    promises(
        "when no root is found at all it says that no workspace manifest was found",
        &[
            "an_unresolvable_inheritance_says_where_the_lookup_went",
            "a_corrupt_ancestor_is_only_a_hint_when_no_workspace_root_was_found",
        ],
    );
    // "If there was one" is the no-candidate half: the orphaned member in the first fixture
    // meets no manifest on its walk, and its message carries no hint.
    promises(
        "names the nearest ancestor manifest that failed to read, if there was one",
        &[
            "an_unresolvable_inheritance_says_where_the_lookup_went",
            "a_corrupt_ancestor_is_only_a_hint_when_no_workspace_root_was_found",
            "the_nearest_corrupt_ancestor_is_reported_although_no_workspace_root_was_found",
        ],
    );
    promises(
        "only as a possible root together with the reason it could not be read — never as the \
         workspace manifest",
        &["a_corrupt_ancestor_is_only_a_hint_when_no_workspace_root_was_found"],
    );

    // The other limb, which *is* the workspace manifest: a root named by `package.workspace`
    // is read, so its failure is a diagnostic of its own and the inheritance message stays
    // bare. The fixtures below assert the exact strings — appending the reason, or renaming
    // the file to anything but "its workspace manifest", reds them. Each also asserts the read
    // failure of its own ("failed to parse" and "failed to read workspace manifest"), which
    // is the root being read and reported in its own right.
    promises(
        "A root reached through `package.workspace` is read and reported in its own right",
        &[
            "a_workspace_root_that_cannot_be_read_is_not_reported_as_missing",
            "a_package_workspace_naming_a_directory_without_a_manifest_is_a_workspace_read_failure",
        ],
    );
    promises(
        "its inheritance message carries no reason of its own and a read-failure diagnostic \
         naming the same file stands above it",
        &[
            "a_workspace_root_that_cannot_be_read_is_not_reported_as_missing",
            "a_package_workspace_naming_a_directory_without_a_manifest_is_a_workspace_read_failure",
        ],
    );

    // The three-way root search, each branch with the fixtures that exercise it. The precedence
    // between them is pinned behaviourally by
    // `package_workspace_is_consulted_before_the_ancestor_walk` and
    // `a_self_declared_workspace_wins_over_package_workspace`; the assertion below pins only
    // that the text states it in that order.
    let root_search = [
        (
            "the consumer manifest itself when it declares `[workspace]`",
            &[
                "a_root_package_inherits_its_own_workspace_dependencies",
                "a_self_declared_workspace_wins_over_package_workspace",
            ][..],
        ),
        (
            "otherwise the root `package.workspace` names",
            &[
                "package_workspace_names_the_workspace_root_directory",
                "a_relative_manifest_path_still_resolves_the_workspace_root",
                "package_workspace_is_consulted_before_the_ancestor_walk",
            ][..],
        ),
        (
            "otherwise the nearest ancestor manifest that parses and declares `[workspace]`",
            &[
                "a_broken_manifest_below_the_real_root_does_not_stop_the_walk",
                "an_unparseable_ancestor_manifest_is_not_an_error_on_its_own",
                "the_walk_climbs_past_an_ancestor_that_parses_and_declares_no_workspace",
            ][..],
        ),
    ];
    for (clause, pinned_by) in root_search {
        promises(clause, pinned_by);
    }
    // Precedence is a claim the three checks above do not make: all three would still pass with
    // the order reversed, and `workspace_root` tries them in exactly this order.
    let found = root_search.map(|(clause, _)| explain.find(clause));
    assert!(
        found[0] < found[1] && found[1] < found[2],
        "`spargen explain E023` states the root search out of the order `workspace_root` \
         performs it; the three branches appear at {found:?}"
    );

    // What is taken from the root once it is found: the first fixture's root carries every
    // version and `serde`'s `derive` while its member declares a bare `workspace = true`, and
    // the second adds `features = ["stream"]` to the member's inherited `reqwest`, which is the
    // member's half of the union.
    let from_the_root: &[&str] = &[
        "workspace_inheritance_uses_the_workspace_version_and_features",
        "a_member_inheriting_plain_and_table_dependencies_with_an_added_feature_passes",
    ];
    promises("taking the version from there", from_the_root);
    promises("the union of both feature lists", from_the_root);

    // The one field that stays with the member, in both directions: required-optional, and
    // forbidden-optional on a crate generated code names unconditionally.
    promises(
        "while `optional` is read from the member",
        &[
            "workspace_inherited_tokio_under_an_alternative_spelling_resolves",
            "an_inherited_member_cannot_make_an_unconditional_crate_optional",
        ],
    );

    // The clause that is the answer to #71 itself: an inherited declaration is accepted rather
    // than reported as missing. Both fixtures assert the audit emits nothing at all for seven
    // crates the member only inherits.
    promises(
        "Inheriting a required crate therefore satisfies the audit",
        from_the_root,
    );

    // Which version is checked (#1235). An unpublished package's lockfile decides its versions:
    // the standalone fixtures keep it beside the package's own manifest, the inherited one at
    // the workspace root, and between them they pass a broad requirement the lockfile resolves
    // above the floor and refuse one it resolves outside the range, holding the version the
    // requirement selects when two are locked.
    let locked: &[&str] = &[
        "an_unpublished_package_is_held_to_the_version_its_lockfile_resolves",
        "a_locked_version_outside_the_supported_range_names_the_lockfile_and_the_floor",
        "the_locked_version_checked_is_the_one_the_requirement_selects",
        "an_inherited_requirement_is_held_to_the_version_the_workspace_lockfile_resolves",
    ];
    promises(
        "When the consuming package sets `publish = false` and a `Cargo.lock` sits at its \
         workspace root (beside its own manifest when no workspace root is found), the version \
         that lockfile resolves for each crate is held to the tested floor and the next breaking \
         line instead of the requirement",
        locked,
    );
    promises(
        "a broad requirement such as `serde = \"1\"` passes when it resolves at or above the \
         floor",
        &[
            "an_unpublished_package_is_held_to_the_version_its_lockfile_resolves",
            "an_inherited_requirement_is_held_to_the_version_the_workspace_lockfile_resolves",
        ],
    );
    promises(
        "otherwise the requirement itself is checked",
        &[
            "a_publishable_package_has_its_requirement_checked_beside_a_lockfile",
            "an_inherited_version_out_of_range_names_its_workspace_dependencies_entry",
        ],
    );
    promises(
        "as it is when that lockfile is missing, cannot be read, or locks no version of the crate \
         the requirement matches for the package",
        &["an_unpublished_package_without_a_usable_lock_has_its_requirement_checked"],
    );
    promises(
        "The requirement is also checked for a package that lies under Cargo's `git/checkouts` \
         or `registry/src` source cache",
        &["an_unpublished_package_in_cargos_source_cache_has_its_requirement_checked"],
    );
    promises(
        "or beside the `.cargo-checksum.json` of a `cargo vendor` or other directory source",
        &["an_unpublished_package_in_a_directory_source_has_its_requirement_checked"],
    );
    promises(
        "which Cargo builds as a dependency of another workspace with that workspace's lockfile",
        &[
            "an_unpublished_package_in_cargos_source_cache_has_its_requirement_checked",
            "an_unpublished_package_in_a_directory_source_has_its_requirement_checked",
        ],
    );
    // Each fixture below pins whole messages, the closing clause that says which version was
    // checked and why included.
    promises(
        "Each version diagnostic says which of the two it checked and why",
        &[
            "a_locked_version_outside_the_supported_range_names_the_lockfile_and_the_floor",
            "a_publishable_package_has_its_requirement_checked_beside_a_lockfile",
            "an_unpublished_package_without_a_usable_lock_has_its_requirement_checked",
        ],
    );
    promises(
        "names the `[workspace.dependencies]` entry and the workspace manifest an inherited \
         requirement is declared in",
        &["an_inherited_version_out_of_range_names_its_workspace_dependencies_entry"],
    );

    // Coverage: the relation above made total. Every check so far is a substring test, so on
    // its own it constrains only the clauses it cites, and a sentence appended or prefixed to
    // the body — contradicting all of them — would leave it green. Here every byte of the body
    // must fall inside exactly one claimed span, or be punctuation, or spell one of these
    // connectives, which join claims without making one. A connective that could reverse a
    // claim ("not", "never", "unless") is deliberately absent.
    const CONNECTIVES: &[&str] = &["and", "so", "then"];
    let mut covered = vec![false; explain.len()];
    for clause in &claimed {
        let at = explain
            .find(clause)
            .expect("each claimed clause was asserted to occur");
        for byte in &mut covered[at..at + clause.len()] {
            assert!(
                !*byte,
                "{clause:?} overlaps a span another `promises` or `unasserted` entry already \
                 claims; each part of the body is classified exactly once"
            );
            *byte = true;
        }
    }
    // Claimed spans begin and end at clause boundaries, which are character boundaries, so
    // each unclaimed run is a valid `str` slice.
    let mut start = 0;
    while start < explain.len() {
        if covered[start] {
            start += 1;
            continue;
        }
        let end = covered[start..]
            .iter()
            .position(|byte| *byte)
            .map_or(explain.len(), |offset| start + offset);
        let run = &explain[start..end];
        let stray = run
            .split(|character: char| !character.is_alphanumeric())
            .find(|word| !word.is_empty() && !CONNECTIVES.contains(word));
        // The unclaimed run is printed: unlike the body, it is not a paste that makes the
        // failure go away, because the fix is a `promises` entry citing a fixture or an
        // `unasserted` entry stating why none exists, each a decision this message cannot take.
        assert!(
            stray.is_none(),
            "`spargen explain E023` says {run:?}, which no `promises` or `unasserted` entry \
             claims. Cite the `#[test]` that makes it true with `promises`, or, if nothing in \
             this module observes it, list it with `unasserted` and the reason."
        );
        start = end;
    }

    // And the body as a whole, against the expected file. This pins drift between the two
    // copies and nothing more: it is symmetric, so text typed into both passes it, and the
    // coverage check above is what refuses an unclassified addition.
    //
    // Deliberately not `assert_eq!`: its output prints the actual value in full, which beside
    // an instruction to update the expected file amounts to handing over the paste that makes
    // any change pass. The point of this assertion is that a reader has to decide the new text
    // is correct, so it reports where the two diverge and nothing more.
    assert!(
        explain == expected,
        "the `E023` explain body no longer matches \
         `spargen/src/runtime_contract_e023_explain.txt`; they first differ at byte {}. Read \
         the new text, satisfy yourself that every clause asserted above is still true of \
         `workspace_root` and `check_declaration`, and only then re-type the change into that \
         file.",
        explain
            .char_indices()
            .zip(expected.chars())
            .find(|((_, actual), expected)| actual != expected)
            .map_or_else(|| explain.len().min(expected.len()), |((at, _), _)| at)
    );
}
