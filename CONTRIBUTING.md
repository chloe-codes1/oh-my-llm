# Contributing

Bug reports and small, focused pull requests are welcome. For a larger change, open an issue first.

Reports from other Macs help most. Say which Mac, how much memory, which model, and what `oml doctor` prints.

```sh
git clone https://github.com/chloe-codes1/oh-my-llm
cd oh-my-llm
git config core.hooksPath .githooks   # checks for private text before each commit
cargo test
```

The tests never touch a real server, your home folder or your agents.

- The rules for code are in [AGENTS.md](AGENTS.md). They are the same for people and agents.
- CI runs the tests on macOS and Linux, `cargo fmt --check`, `cargo clippy` with warnings as errors, a build with the oldest supported Rust, and the private text check.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org): `fix(status): show a stopped service`. One commit, one reason.
- Add user-visible changes to `CHANGELOG.md`.

## Private text

```sh
scripts/check-private.sh
```

It refuses home folder paths and email addresses. To refuse your own words too, such as your server's name, list them one per line in `~/.config/oh-my-llm/private-words`. That file stays on your machine. The commit hook also looks for those words in the name and email that Git is about to write into the commit.

## Release

1. Set the version in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and move the entries in `CHANGELOG.md` under it.
2. Tag the commit `vX.Y.Z` and push the tag. The release workflow builds the programs, attaches `oml.rb` and copies it to the `homebrew-tap` repository.

The last step uses the secret `TAP_KEY`, a deploy key that can write only to `homebrew-tap`.
