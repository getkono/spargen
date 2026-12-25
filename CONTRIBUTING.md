# Contributing

You need [Rust](https://rustup.rs) (`rust-toolchain.toml` selects the version) and
[mise](https://github.com/jdx/mise).

```bash
mise install      # pinned tools
mise run hooks    # git hooks, once per clone
mise run check    # build
mise run test     # tests
mise tasks        # everything else
```

- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`,
  `fix:`, `docs:`, …); hooks and CI enforce it.
- A bug fix starts with a fixture that reproduces the bug.
- [`AGENTS.md`](AGENTS.md) describes the workspace layout and the invariants every change keeps.
