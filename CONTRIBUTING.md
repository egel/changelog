# Contributing

Thanks for helping out. This file covers the developer-facing bits that don't
belong in the README: how to hack on the code, and how to keep the agent
skill wired up while you work.

## Building and testing

```sh
cargo build --release   # binary at target/release/changelog
cargo test              # unit + integration tests (insta snapshots)
```

Integration tests are snapshot tests powered by
[insta](https://insta.rs). Each test compares its output against a committed
`.snap` file in `tests/snapshots/`, so those files are part of the repo.
Commit them whenever you intentionally change a test's expected output.

When a test fails, insta writes the new output next to the snapshot as
`<name>.snap.new` instead of failing silently. Review the diff, then either
accept it (replace the old snapshot, e.g. with `cargo insta accept` or by
moving the file over the `.snap`) or reject it (delete the file). Never
commit `.snap.new` files. They're pending reviews, not assertions.

## Installing the binary

Contributors usually want the version they're editing on their `PATH`, not
a released copy. Build and install from your local checkout:

```sh
cargo install --path .
```

This compiles in release mode and puts the `changelog` binary in
`~/.cargo/bin`, overwriting any earlier install. Re-run it after pulling or
whenever you want to test your local changes in real usage.

To keep a scratch build around without touching your installed binary,
`cargo build --release` leaves one at `target/release/changelog` that you
can run directly.

## Installing the skill for development

The skill lives in this repo at `skills/changelog/SKILL.md`. As a regular
user you'd copy it into your agent's skills directory, but while hacking on
this repo that gets old fast: every edit means another copy.

Instead, symlink it. Your agent then always runs the version from your
checkout, so changes to the skill show up on the next session without any
copying.

```sh
# OpenCode
mkdir -p ~/.config/opencode/skills
ln -s "$(pwd)/skills/changelog" ~/.config/opencode/skills/changelog

# Claude Code
mkdir -p ~/.claude/skills
ln -s "$(pwd)/skills/changelog" ~/.claude/skills/changelog
```

Run the `ln -s` from the repo checkout, and point it at the `skills/changelog`
directory itself, not the `SKILL.md` file inside it. Agents discover skills
by folder, so the directory needs the `name` and `SKILL.md` inside.

To remove the link later, just delete the symlink (`rm` on the link only,
not the repo directory). And note the symlink works best for one repo
checkout: if you switch branches and the skill changes, the running agent
still holds the version it read at startup.

## Pull requests

Keep the scope of a PR small and tell us why the change matters. If you
change behavior that affects output, add or update a snapshot test. If you
touch the CLI surface, update the README so the command reference stays
honest.
