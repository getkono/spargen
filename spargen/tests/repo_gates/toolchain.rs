//! The Rust toolchain every gate runs on and the tool versions CI installs: the `stable` channel
//! `rust-toolchain.toml` names, the workspace `rust-version` the `msrv` gate reads, and
//! `mise.toml`'s `[tools]` pins.

use std::collections::{BTreeMap, BTreeSet};

use crate::repo::{ci_job_runs, mise_commands, mise_tasks, read, workflow};
use crate::{workflow_files, workflow_jobs};

/// The line every `msrv` gate command opens with: the toolchain it checks on is the `rust-version`
/// the manifest declares, read at run time, so no release is spelled in CI or `mise.toml`.
const MSRV_READ: &str = "msrv=$(cargo metadata --no-deps --format-version 1 | jq -er \
                         '.packages[] | select(.name == \"spargen\") | .rust_version')";

/// The MSRV check the gate runs against the committed lockfile and again against a fresh one.
const MSRV_CHECK: &str = "cargo +\"$msrv\" check --workspace --all-features --locked";

#[test]
fn the_msrv_gate_runs_on_the_declared_rust_version() {
    // A toolchain file overrides rustup's default toolchain, so installing the MSRV only sets a
    // default the file outranks: CI's msrv job once ran a bare `cargo check` on the file's
    // toolchain, and the log said it "is currently in use (overridden by
    // '.../rust-toolchain.toml')". Only an explicit `cargo +<toolchain>` outranks the file. The
    // pairing test holds the two sides to each other, so reverting both to a bare `cargo check`
    // would pass it; this holds both to the manifest's `rust-version`, read rather than spelled,
    // and to the two resolutions the floor must build: the committed lockfile, and the fresh one
    // a downstream user gets today.
    let manifest: toml::Table = toml::from_str(&read("Cargo.toml")).expect("Cargo.toml parses");
    assert!(
        manifest["workspace"]["package"]["rust-version"]
            .as_str()
            .is_some(),
        "the workspace declares `rust-version`, which the msrv gate reads"
    );
    let spargen: toml::Table =
        toml::from_str(&read("spargen/Cargo.toml")).expect("spargen/Cargo.toml parses");
    assert_eq!(
        spargen["package"]["rust-version"]["workspace"].as_bool(),
        Some(true),
        "`spargen` inherits the workspace `rust-version`, the one `MSRV_READ` reads off it"
    );
    // Edition 2021's resolver 2 resolves without regard to `rust-version`; only this setting
    // makes the fresh lockfile the floor can build, rather than one it fails on for a reason no
    // downstream user meets.
    let config: toml::Table =
        toml::from_str(&read(".cargo/config.toml")).expect(".cargo/config.toml parses");
    assert_eq!(
        config["resolver"]["incompatible-rust-versions"].as_str(),
        Some("fallback"),
        "`.cargo/config.toml` must set `[resolver] incompatible-rust-versions = \"fallback\"`, \
         or the msrv gate's fresh resolution picks releases newer than `rust-version` allows"
    );

    let tasks = mise_tasks();
    let local = mise_commands(&tasks, "msrv");
    let ci = ci_job_runs("msrv");
    for (side, commands) in [("`mise run msrv`", local), ("CI's `msrv` job", ci)] {
        assert!(!commands.is_empty(), "{side} runs nothing");
        for command in &commands {
            let mut lines = command.trim().lines().map(str::trim);
            assert_eq!(
                lines.next(),
                Some(MSRV_READ),
                "{side} runs `{command}`, which does not open by reading `rust-version` into \
                 `$msrv` (`MSRV_READ`)"
            );
            let mut checks = Vec::new();
            for line in lines {
                for words in shell_commands(line) {
                    let Some(sub) = cargo_subcommand(&words) else {
                        continue;
                    };
                    match (toolchain_override(&words, sub), words[sub]) {
                        // The fresh resolution runs on the development toolchain, whose resolver
                        // reads `.cargo/config.toml`; what it resolves is then checked at the MSRV.
                        (None, "generate-lockfile") => checks.push("generate-lockfile"),
                        (Some("+\"$msrv\""), _) => {
                            if line == MSRV_CHECK {
                                checks.push("check");
                            }
                        }
                        _ => panic!(
                            "{side} runs `{line}`, which is not a `cargo +\"$msrv\"` call; \
                             without it `rust-toolchain.toml` selects the latest stable, not \
                             `rust-version`"
                        ),
                    }
                }
            }
            assert_eq!(
                checks,
                ["check", "generate-lockfile", "check"],
                "{side} must run `{MSRV_CHECK}` against the committed lockfile, then \
                 `cargo generate-lockfile`, then the same check against the fresh lockfile"
            );
        }
    }
}

/// The `+<toolchain>` word a cargo call carries before its subcommand at `sub`, if any:
/// `Some("+\"$msrv\"")` for `cargo +"$msrv" check`, `None` for a bare `cargo check`.
fn toolchain_override<'a>(words: &[&'a str], sub: usize) -> Option<&'a str> {
    sub.checked_sub(1)
        .map(|at| words[at])
        .filter(|word| word.starts_with('+'))
}

/// Whether a toolchain word (`+1.88.0`, `1.88`, `nightly-2026-01-01`) names one concrete release
/// rather than a channel or a variable.
fn names_a_release(word: &str) -> bool {
    let name = word.trim_start_matches('+');
    name.starts_with(|c: char| c.is_ascii_digit())
        || name
            .strip_prefix("nightly-")
            .or_else(|| name.strip_prefix("beta-"))
            .is_some_and(|date| date.starts_with(|c: char| c.is_ascii_digit()))
}

/// The `dtolnay/rust-toolchain@` refs a workflow job may install besides `stable`, as (file, job,
/// ref, why).
const TOOLCHAIN_EXCEPTIONS: [(&str, &str, &str, &str); 1] = [(
    "ci.yml",
    "runtime-dependencies",
    "nightly",
    "`-Z direct-minimal-versions` exists only on nightly; the one toolchain besides stable, named \
     in .claude/rules/ci-gates.md",
)];

#[test]
fn ci_installs_the_stable_toolchain_this_file_names() {
    // `rust-toolchain.toml` selects the toolchain for every local `cargo` call, so for every
    // `mise run` gate, and CI's toolchain steps install the same channel. That channel is the
    // latest stable release: a concrete release held new syntax, lints and compiler work back
    // until someone bumped it in a dozen places, while Rust's stability promise means a new
    // release breaks only what the repository then fixes (.claude/rules/ci-gates.md). So the file
    // names `stable`, every toolchain step installs `@stable` unless TOOLCHAIN_EXCEPTIONS says
    // why, and no gate command spells a release, which would be a pin of its own; the MSRV gate
    // reads its release from the manifest (`the_msrv_gate_runs_on_the_declared_rust_version`).
    let file: toml::Table =
        toml::from_str(&read("rust-toolchain.toml")).expect("rust-toolchain.toml parses");
    let channel = file["toolchain"]["channel"]
        .as_str()
        .expect("`rust-toolchain.toml` sets `[toolchain] channel`");
    assert_eq!(
        channel, "stable",
        "`rust-toolchain.toml` sets `channel = {channel:?}`; the development toolchain is the \
         latest stable release, and `rust-version` is the floor the msrv gate holds"
    );

    // A `cargo +<release>` or a `rustup` call naming one, such as `+1.88.0` or `nightly-2026-01-01`.
    let spelled = |line: &str| {
        shell_commands(line).into_iter().any(|words| {
            let cargo = cargo_subcommand(&words)
                .and_then(|sub| toolchain_override(&words, sub))
                .is_some_and(names_a_release);
            let rustup =
                words.first() == Some(&"rustup") && words.iter().copied().any(names_a_release);
            cargo || rustup
        })
    };
    let tasks = mise_tasks();
    for task in tasks.keys() {
        for command in mise_commands(&tasks, task) {
            for line in command.lines() {
                assert!(
                    !spelled(line),
                    "`mise run {task}` runs `{line}`, which names a concrete Rust release; \
                     gates run on the toolchain file's `stable`, or on `rust-version` read from \
                     the manifest"
                );
            }
        }
    }

    let mut used = BTreeSet::new();
    let mut seen = 0usize;
    for file in workflow_files() {
        let workflow = workflow(&file);
        for (job, steps) in workflow_jobs(&file, &workflow) {
            for step in steps {
                if let Some(run) = step["run"].as_str() {
                    for line in run.lines() {
                        assert!(
                            !spelled(line),
                            "`{file}`'s `{job}` job runs `{line}`, which names a concrete Rust \
                             release; gates run on `stable`, or on `rust-version` read from the \
                             manifest"
                        );
                    }
                }
                let Some(uses) = step["uses"].as_str() else {
                    continue;
                };
                let lowered = uses.to_ascii_lowercase();
                let Some(reference) = lowered.strip_prefix("dtolnay/rust-toolchain@") else {
                    continue;
                };
                seen += 1;
                assert!(
                    step["with"]["toolchain"].is_badvalue(),
                    "`{file}`'s `{job}` job passes `with: {{ toolchain: … }}` to `{uses}`, which \
                     overrides the ref; name the toolchain in the ref alone"
                );
                if reference == channel {
                    continue;
                }
                let exception = TOOLCHAIN_EXCEPTIONS
                    .iter()
                    .position(|(f, j, r, _)| *f == file && *j == job && *r == reference);
                let Some(exception) = exception else {
                    panic!(
                        "`{file}`'s `{job}` job installs `{uses}`, and `rust-toolchain.toml` names \
                         `{channel}`; a local gate and its CI job must run the same channel. \
                         Install `@{channel}`, or name a deliberate exception in \
                         TOOLCHAIN_EXCEPTIONS"
                    )
                };
                used.insert(exception);
            }
        }
    }
    assert!(
        seen > 0,
        "no workflow installs a Rust toolchain; this test reads nothing"
    );
    for (index, (file, job, reference, why)) in TOOLCHAIN_EXCEPTIONS.iter().enumerate() {
        assert!(!why.is_empty(), "a toolchain exception must say why");
        assert!(
            used.contains(&index),
            "TOOLCHAIN_EXCEPTIONS names `{reference}` for `{file}`'s `{job}` job, which installs no \
             such toolchain; drop the stale exception"
        );
    }
}

/// `mise.toml` `[tools]` entries CI has no counterpart for, each with why. Every other pinned tool
/// must be installed by CI at exactly the pinned version.
const LOCAL_ONLY_TOOLS: [(&str, &str); 1] = [(
    "hk",
    "the git hook manager; CI runs each gate's commands itself and installs no hooks",
)];

/// `mise.toml`'s `[tools]` as tool name to pinned version. The name drops the backend
/// (`cargo:convco` is `convco`, `aqua:EmbarkStudios/cargo-deny` is `cargo-deny`), which is the
/// name `cargo install` and `taiki-e/install-action` spell the same tool with.
fn mise_tool_pins() -> BTreeMap<String, String> {
    let mise: toml::Table = toml::from_str(&read("mise.toml")).expect("mise.toml must parse");
    let tools = mise["tools"]
        .as_table()
        .expect("`mise.toml` must carry a `[tools]` table");
    tools
        .iter()
        .map(|(key, version)| {
            let name = key.rsplit_once(':').map_or(key.as_str(), |(_, tool)| tool);
            let name = name.rsplit_once('/').map_or(name, |(_, tool)| tool);
            let version = version
                .as_str()
                .unwrap_or_else(|| panic!("`[tools] {key}` must be a version string"));
            assert!(
                !version.is_empty() && version.split('.').all(|part| part.parse::<u64>().is_ok()),
                "`[tools] {key} = {version:?}` is not an exact version, so what mise installs \
                 moves without a commit and nothing can hold CI to it"
            );
            (name.to_owned(), version.to_owned())
        })
        .collect()
}

/// The `(tool, version)` pairs a line's `cargo [+<toolchain>] install` / `binstall` commands
/// install, with `None` for a tool installed without a version (whatever is newest at run time).
fn cargo_installs(line: &str) -> Vec<(String, Option<String>)> {
    // Flags of `cargo install` that take a value, so the value is not read as a crate name.
    const VALUED: [&str; 16] = [
        "--version",
        "--vers",
        "--root",
        "--git",
        "--branch",
        "--tag",
        "--rev",
        "--path",
        "--registry",
        "--index",
        "--target",
        "--features",
        "-F",
        "--profile",
        "--jobs",
        "-j",
    ];
    let mut found = Vec::new();
    for command in shell_commands(line) {
        // `cargo install`, and `cargo +<toolchain> install`: a toolchain override between the two
        // words changes which cargo runs, not what it installs.
        let Some(sub) = cargo_subcommand(&command) else {
            continue;
        };
        if !["install", "binstall"].contains(&command[sub]) {
            continue;
        }
        let mut version = None;
        let mut crates = Vec::new();
        let mut rest = command[sub + 1..].iter();
        while let Some(word) = rest.next() {
            if let Some((flag, value)) = word.split_once('=') {
                if flag == "--version" || flag == "--vers" {
                    version = Some(value.to_owned());
                }
                continue;
            }
            if *word == "--version" || *word == "--vers" {
                version = rest.next().map(|value| (*value).to_owned());
            } else if VALUED.contains(word) {
                rest.next();
            } else if !word.starts_with('-') {
                crates.push(*word);
            }
        }
        found.extend(crates.into_iter().map(|krate| match krate.split_once('@') {
            Some((name, pinned)) => (name.to_owned(), Some(pinned.to_owned())),
            None => (krate.to_owned(), version.clone()),
        }));
    }
    found
}

/// A shell line split into its simple commands (at `&&`, `||`, `;`, `|`), each as its words
/// with leading `VAR=value` assignments and shell keywords (`if`, `then`, `!`, ...) dropped, so
/// the first word is the program that runs.
fn shell_commands(line: &str) -> Vec<Vec<&str>> {
    let mut commands = vec![Vec::new()];
    for word in line.split_whitespace() {
        // A separator glued to a word (`check;`) still ends the command.
        let (word, ends) = match word.strip_suffix(';') {
            Some(stripped) => (stripped, true),
            None => (word, false),
        };
        if ["&&", "||", ";", "|"].contains(&word) {
            commands.push(Vec::new());
            continue;
        }
        let current = commands.last_mut().expect("never empty");
        let leading = current.is_empty();
        let keyword = [
            "if", "then", "else", "elif", "do", "while", "until", "!", "exec",
        ];
        let assignment = word
            .split_once('=')
            .is_some_and(|(name, _)| !name.is_empty() && !name.starts_with('-'));
        if !(leading && (keyword.contains(&word) || assignment || word.is_empty())) {
            current.push(word);
        }
        if ends {
            commands.push(Vec::new());
        }
    }
    commands.retain(|command| !command.is_empty());
    commands
}

/// The index of `cargo`'s subcommand in a simple command, past an optional `+<toolchain>`.
/// `cargo` is looked for anywhere in the command, not only first, so a wrapper (`time cargo
/// install …`) cannot hide it; a false match fails loudly rather than passing silently.
fn cargo_subcommand(command: &[&str]) -> Option<usize> {
    let cargo = command
        .iter()
        .position(|word| *word == "cargo" || word.ends_with("/cargo"))?;
    let sub = if command
        .get(cargo + 1)
        .is_some_and(|word| word.starts_with('+'))
    {
        cargo + 2
    } else {
        cargo + 1
    };
    (sub < command.len()).then_some(sub)
}

/// The `[tools]`-pinned tools a shell line runs: `cargo [+<toolchain>] <sub>` runs `cargo-<sub>`
/// where that is pinned, and a pinned tool's name anywhere in any other command runs it
/// (`mdbook build`, `convco check`). Installing a tool is not running it.
fn tools_run(line: &str, pins: &BTreeMap<String, String>) -> BTreeSet<String> {
    let mut tools = BTreeSet::new();
    for command in shell_commands(line) {
        if let Some(sub) = cargo_subcommand(&command) {
            if ["install", "binstall"].contains(&command[sub]) {
                continue;
            }
            tools.insert(format!("cargo-{}", command[sub]));
        }
        for word in command {
            tools.insert(word.rsplit('/').next().unwrap_or(word).to_owned());
        }
    }
    tools.retain(|tool| pins.contains_key(tool));
    tools
}

/// The readers `ci_installs_exactly_the_tool_versions_mise_pins` judges CI by, pinned on fixture
/// lines rather than on whatever the workflows say today: a reader that stopped splitting a line,
/// finding a version, or seeing a run would otherwise leave that test passing over nothing.
#[test]
fn the_tool_reader_reads_installs_and_runs_from_shell_lines() {
    assert_eq!(
        shell_commands(
            "FOO=1 cargo +1.88.0 install x && if ! convco check; then exit 1; fi | tee y"
        ),
        [
            &["cargo", "+1.88.0", "install", "x"][..],
            &["convco", "check"],
            &["exit", "1"],
            &["fi"],
            &["tee", "y"],
        ],
        "commands split at every separator, a glued `;` included, with leading assignments and \
         keywords dropped"
    );

    assert_eq!(
        cargo_installs(
            "cargo install --locked cargo-hack@0.6.37 && cargo +nightly install \
             --version=0.19.9 cargo-deny cargo-audit --root /opt && cargo binstall mdbook"
        ),
        [
            ("cargo-hack".to_owned(), Some("0.6.37".to_owned())),
            ("cargo-deny".to_owned(), Some("0.19.9".to_owned())),
            ("cargo-audit".to_owned(), Some("0.19.9".to_owned())),
            ("mdbook".to_owned(), None),
        ],
        "an `@` version, a `--version=` for every crate of its command, a valued flag's value \
         skipped, and an unversioned install read as `None`"
    );
    assert!(cargo_installs("cargo deny check && mdbook build").is_empty());

    let pins: BTreeMap<String, String> = ["cargo-deny", "cargo-hack", "mdbook", "convco"]
        .into_iter()
        .map(|tool| (tool.to_owned(), "1.0.0".to_owned()))
        .collect();
    assert_eq!(
        tools_run(
            "cargo +1.88.0 hack check && mdbook build docs && cargo install cargo-deny@1.0.0 \
             && ./bin/convco check | grep unpinned",
            &pins
        ),
        BTreeSet::from(["cargo-hack", "mdbook", "convco"].map(str::to_owned)),
        "a cargo subcommand runs its `cargo-<sub>`, a pinned name runs under any path, and an \
         install runs nothing"
    );
}

#[test]
fn ci_installs_exactly_the_tool_versions_mise_pins() {
    // The pairing test holds each CI job's commands identical to its mise task's, but a command
    // is only identical if the binary running it is: `cargo deny check` under cargo-deny 0.19.9
    // and under 0.20.2 are different audits (0.20.0 added a lint and removed CLI flags), and CI's
    // deny gate ran the action's bundled 0.20.2 while mise pinned 0.19.9 (#228). The same held for
    // cargo-hack, which CI installed at whatever was newest. So every tool CI installs must be one
    // `[tools]` pins, at exactly that version, and every pinned tool must be installed by CI
    // unless LOCAL_ONLY_TOOLS says why not. A gate action that carries its own copy of a pinned
    // tool is caught by the second half: the tool is then pinned but never installed. And since
    // jobs share no runner, a job that runs a pinned tool must install it itself, before running
    // it; an install in another job proves nothing about this one.
    /// One thing a step does to a pinned tool: install `(name, version)`, or run it.
    enum Event {
        Install((String, Option<String>)),
        Run(String),
    }
    let pins = mise_tool_pins();
    let mut installed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Every run of a pinned tool the scan saw. CI runs several (`cargo deny`, `mdbook`,
    // `convco`), so a scan that saw none has stopped reading the steps, and every install check
    // above it would hold vacuously.
    let mut runs_seen = 0usize;
    for file in workflow_files() {
        let workflow = workflow(&file);
        for (job, steps) in workflow_jobs(&file, &workflow) {
            // What this job has installed so far: a tool a job runs must be installed by that
            // job, earlier, since jobs share no runner. A pin installed by some other job would
            // pass a workflow-wide check while this job ran whatever the runner image carries.
            let mut in_job = BTreeSet::new();
            for step in steps {
                // The step's installs and runs in the order the step performs them, so a `run: |`
                // block that runs a tool on one line and installs it on a later one is caught:
                // only an install on an earlier command, line, or step precedes a run.
                let mut events = Vec::new();
                if let Some(uses) = step["uses"].as_str() {
                    let lowered = uses.to_ascii_lowercase();
                    if lowered.starts_with("taiki-e/install-action@") {
                        // `taiki-e/install-action@<tool>` installs the newest release of `<tool>`;
                        // only `with: { tool: <tool>@<version> }` names a version.
                        let tools = step["with"]["tool"].as_str().unwrap_or_else(|| {
                            panic!(
                                "`{file}`'s `{job}` job uses `{uses}` without `with: {{ tool: … }}`, \
                                 which installs the newest release rather than the version \
                                 `mise.toml` pins; use `taiki-e/install-action@v2` with \
                                 `tool: <name>@<version>`"
                            )
                        });
                        for tool in tools.split([',', '\n']).map(str::trim) {
                            if tool.is_empty() {
                                continue;
                            }
                            events.push(Event::Install(match tool.split_once('@') {
                                Some((name, version)) => {
                                    (name.to_owned(), Some(version.to_owned()))
                                }
                                None => (tool.to_owned(), None),
                            }));
                        }
                    } else if lowered.starts_with("release-plz/action@") {
                        // The action installs release-plz itself, at its `version:` input or, when
                        // that is absent, at a default that moves with the action's ref. It is
                        // the binary that writes the published CHANGELOG, so it must be the one
                        // `mise run release-preview` previews with (#190).
                        events.push(Event::Install((
                            "release-plz".to_owned(),
                            step["with"]["version"].as_str().map(str::to_owned),
                        )));
                    }
                }
                if let Some(run) = step["run"].as_str() {
                    for line in run.lines() {
                        for command in shell_commands(line) {
                            // One simple command re-joined parses back to itself alone.
                            let command = command.join(" ");
                            events.extend(cargo_installs(&command).into_iter().map(Event::Install));
                            events.extend(tools_run(&command, &pins).into_iter().map(Event::Run));
                        }
                    }
                }
                for event in events {
                    let (tool, version) = match event {
                        Event::Install(install) => install,
                        Event::Run(tool) => {
                            runs_seen += 1;
                            assert!(
                                in_job.contains(&tool),
                                "`{file}`'s `{job}` job runs `{tool}` without installing it \
                                 earlier in the same job; jobs share no runner, so it would run \
                                 whatever binary the runner carries rather than the {} `[tools]` \
                                 in mise.toml pins",
                                pins[&tool]
                            );
                            continue;
                        }
                    };
                    let pinned = pins.get(&tool).unwrap_or_else(|| {
                        panic!(
                            "`{file}`'s `{job}` job installs `{tool}`, which `[tools]` in \
                             mise.toml does not pin; the mise task that runs it locally would \
                             run whatever is on PATH"
                        )
                    });
                    assert_eq!(
                        version.as_deref(),
                        Some(pinned.as_str()),
                        "`{file}`'s `{job}` job installs `{tool}` at {version:?}, and `[tools]` in \
                         mise.toml pins {pinned}; the two gates must run the same binary"
                    );
                    installed
                        .entry(tool.clone())
                        .or_default()
                        .insert(job.to_owned());
                    in_job.insert(tool);
                }
            }
        }
    }

    assert!(
        runs_seen > 0,
        "no workflow step runs a `[tools]`-pinned tool; the scan has stopped reading `run:` lines"
    );
    for (tool, why) in LOCAL_ONLY_TOOLS {
        assert!(!why.is_empty(), "a local-only tool must say why");
        assert!(
            pins.contains_key(tool),
            "LOCAL_ONLY_TOOLS names `{tool}`, which `[tools]` in mise.toml does not pin"
        );
        assert!(
            !installed.contains_key(tool),
            "LOCAL_ONLY_TOOLS names `{tool}`, which CI installs; drop it from the list"
        );
    }
    for tool in pins.keys() {
        assert!(
            installed.contains_key(tool) || LOCAL_ONLY_TOOLS.iter().any(|(local, _)| local == tool),
            "`[tools]` in mise.toml pins `{tool}`, and no CI job installs it: either CI runs its \
             gate through a binary it gets some other way (an action's bundled copy, a runner \
             image's), whose version nothing holds to the pin, or the tool is local-only and \
             belongs in LOCAL_ONLY_TOOLS with why"
        );
    }
}
