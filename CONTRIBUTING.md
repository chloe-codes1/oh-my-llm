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
- CI runs the tests on macOS and Linux, `cargo fmt --check`, `cargo clippy` with warnings as errors, a build with the oldest supported Rust, and the private text check. `main` takes only pull requests that pass.
- One pull request, one reason. It becomes one commit.
- The title follows [Conventional Commits](https://www.conventionalcommits.org): `fix(status): show a stopped service`. A `feat`, `fix` or `perf` title becomes a line in the changelog, so say what changes for the user. Leave `CHANGELOG.md` alone.

### The description

Fill in the template: the goal, what changes, a flowchart of the path that changed, and the evidence. CI refuses an empty part. The flowchart is only for `feat`, `fix`, `perf` and `refactor`.

### A fix proves itself

For a `fix:` title, CI runs your tests in `tests/` on the code before the change. They must build there, and one must fail. Try it first:

```sh
scripts/fails-before.sh origin/main
```

When no such test is possible, write `No failing test: REASON` on a line of its own in the description. The check then passes with a warning, and the reviewer judges the reason.

## Automatic merge

A maintainer can add the `automerge` label to a pull request from a branch of this repository, and run this on their own computer, by hand or on a schedule:

```sh
scripts/automerge.sh
```

For each labeled pull request whose required checks pass:

1. Codex reads the change and answers `merge` or `person`. It can read only a copy of the change: no other folder, no network, and nothing to write to. The answer is a comment on the pull request. Its instructions are in [.github/review.md](.github/review.md).
2. When the answer is `merge` without a finding, the script merges exactly the commit that was reviewed.

A new commit or a new description starts the review again. Remove the label to stop.

Only a change to the code that reads and shows the status, the tests and two of the guides can merge this way. A person merges everything else: a release, and a change to CI, dependencies, where prompts go, what changes the server, or what people and agents are told to run. [scripts/person-only.sh](scripts/person-only.sh) has the list. Run the script from a clean copy of `main`, so that a pull request cannot change the rules for itself.

The script uses the `gh` and `codex` logins of that computer. The repository holds no key for it.

## Private text

```sh
scripts/check-private.sh
```

It refuses home folder paths and email addresses. To refuse your own words too, such as your server's name, list them one per line in `~/.config/oh-my-llm/private-words`. That file stays on your machine. The commit hook also looks for those words in the name and email that Git is about to write into the commit.

## Release

[release-plz](https://release-plz.dev) keeps a pull request named `chore: release vX.Y.Z` open, with the next version and its changelog.

1. Open it and press **Approve workflows to run**, because GitHub does not start checks for a bot by itself.
2. Correct the changelog there if you want. Do it last: when another pull request is merged, release-plz writes a new one.
3. Merge it. The workflow tags the commit, builds the programs, publishes the release and updates the Homebrew formula.

If a job fails, for example because no macOS runner was free, use **Re-run failed jobs**, not **Re-run all jobs**: the tag exists by then, so a full run builds nothing. If that happened, delete the draft and release the next version, because a release tag cannot be deleted. The release stays a draft until every program is there.

The last step uses the secret `TAP_KEY`, a deploy key that can write only to `homebrew-tap`.
