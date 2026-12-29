# Working in this repository

`oml` watches an LLM server on a Mac and starts coding agents on its model.

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
scripts/check-private.sh
```

## Where things are

- `src/config.rs` reads the config and refuses anything unsafe. After that, trust the types.
- `src/ssh.rs` is the only module that runs ssh.
- `src/status.rs` holds the script that runs on the server and the parser of its answer. `src/view.rs` draws the result.
- `src/agents.rs` starts Claude Code and Codex. `src/doctor.rs` checks the setup.
- `src/app.rs` serves `src/app.html` to this computer only. `src/sessions.rs` finds the running agents, whoever started them. `src/tuios.rs` knows their panes, and is the only module that runs tuios.

## Rules

- No host, account, model or path of a real person in code, tests or docs. They belong in the config file.
- Never ask for, read or store a password or token. Hand the terminal to the program that needs it.
- A command that changes the server has `--dry-run`, and running it twice gives the same result.
- A command that reads has `--json`. Do not rename or remove a JSON field or an exit code.
- Text from the server or the config that reaches a shell goes through `config::Name`, or is quoted.
- A value that cannot be read is `None`, not zero.
- Never test against a real server. `tests/cli/home.rs` gives a temporary home with stand-in programs.
- A behavior change comes with a test that fails without it. Test through the command. For a fix, `scripts/fails-before.sh origin/main` proves it, and CI runs it too.
- Work on a branch and open a pull request. Its title is the changelog line. Fill in every part of the template: the goal, what changes, a flowchart of the path that changed, and the evidence. Do not edit `CHANGELOG.md` or the version. Only a person adds the `automerge` label.
- Comment only a reason that the code cannot show.
