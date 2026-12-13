# changelog

![changelog banner](.github/assets/banner.svg)

A Rust CLI that arranges commits between git tags into a
[Keep a Changelog](https://keepachangelog.com/en/1.0.0/) formatted
`CHANGELOG.md`.

You write commits, it writes the changelog:

- Sections land automatically: `feat` goes to Added, `fix` goes to Fixed, and
  so on, following Conventional Commits
- Scoped commits like `fix(git)` group under one bullet instead of five noisy
  lines
- `[Unreleased]` becomes `[1.0.0] - today` with a single `--release` flag
- Version headings link back to compare views on GitHub or GitLab
- `changelog suggest` reads the commits and recommends the next semver bump

## How it works

You keep writing commit messages the way you already do. The tool does the
sorting. Anything following [Conventional Commits](https://www.conventionalcommits.org)
lands in the right section automatically:

| Commit type                                     | Section                                     |
| ----------------------------------------------- | ------------------------------------------- |
| `feat`                                          | Added                                       |
| `fix`                                           | Fixed                                       |
| `perf`, `refactor`                              | Changed                                     |
| `revert`, `remove`                              | Removed                                     |
| `deprecated`                                    | Deprecated                                  |
| `security`                                      | Security                                    |
| `feat!` / `BREAKING CHANGE:`                    | Added/Changed with a `**BREAKING:**` marker |
| `chore`, `docs`, `style`, `ci`, `test`, `build` | skipped                                     |
| anything else                                   | Uncategorized                               |

Commits that share a scope are grouped under one bullet, so a handful of
`fix(git)` commits reads as one topic instead of five noisy lines:

```markdown
### Fixed

- **git**:
  - add ignore orig files while merging
  - remove broken scopes alias
- **cicd**: add lint check
- handle empty body
```

## Typical workflow

The tool reads commits between git tags, so the changelog is only as good as
your tags: make a release, tag it, push the tag.

**First time on an existing repo**, scaffold the file from history:

```sh
changelog init --with-history
```

**Day to day**, nothing changes: commit with Conventional Commits (`feat:`,
`fix:`) and let the tool sort them later. `chore`, `docs`, `ci` and friends
are skipped automatically.

**When you release:**

```sh
changelog --in-place --release 1.0.0   # [Unreleased] -> [1.0.0] - today, fresh [Unreleased]
git tag v1.0.0 && git push --tags
```

That's the whole loop. Need to fix something up after the fact? Regenerate a
specific range with `--from`/`--to`, rebuild everything with `--all`, or run
`changelog suggest` to get a semver bump recommendation from the commits.

## Command reference

```sh
changelog                             # latest tag -> HEAD, print [Unreleased] to stdout
changelog init                        # scaffold a fresh CHANGELOG.md (refuses to overwrite)
changelog init --force                # overwrite an existing file
changelog init --with-history         # init + pre-populate [Unreleased] from commits
changelog --from v1.2.0 --to v1.3.0   # explicit range
changelog --all                       # full history, one section per tag
changelog --in-place                  # splice the section into the existing CHANGELOG.md
changelog --in-place --dry-run        # preview the changes without writing
changelog --in-place --release 1.0.0  # [Unreleased] -> [1.0.0] - today, fresh [Unreleased]
changelog suggest                     # suggest the next semver version (feat -> minor, fix -> patch, breaking -> major)
```

## Configuration (`.changelogrc.toml`)

Most repos won't need this, but if your commit style doesn't quite fit, the
config file has two knobs:

```toml
# Exclude commits whose subject contains any of these substrings.
exclude = ["internal refactor"]

# Custom Conventional Commit type -> section mapping.
# Sections: Added, Changed, Deprecated, Removed, Fixed, Security,
#           Uncategorized, Skip
[types]
"exp" = "Added"
"ops" = "Skip"
```

## Version links

If the repository has a GitHub or GitLab `origin` remote, generated sections
link their version headings the way Keep a Changelog recommends:

```markdown
## [Unreleased]

## [3.2.0] - 2026-11-22

...

[unreleased]: https://github.com/egel/dotfiles/compare/v3.1.0...HEAD
[3.2.0]: https://github.com/egel/dotfiles/compare/v3.1.0...v3.2.0
[3.1.0]: https://github.com/egel/dotfiles/compare/v3.0.0...v3.1.0
```

The URL comes from the `origin` remote (ssh and https both work). Repos
without a usable remote keep the plain headings from before, so nothing
changes for them. Two knobs in `.changelogrc.toml`:

```toml
[links]
enabled = false                            # turn link generation off
repository = "https://github.com/egel/dotfiles"  # override the detected URL
```

## Installing the skill

The repo ships an agent skill at `skills/changelog/SKILL.md`. It teaches
agents like Claude Code or OpenCode how to run the tool for you: init a
changelog, cut releases, suggest a semver bump, and so on.

To use it, copy it into your agent's skills directory:

```sh
mkdir -p ~/.config/opencode/skills
cp -r skills/changelog ~/.config/opencode/skills/
```

For Claude Code the skills directory is `~/.claude/skills/` instead. Restart
the agent afterwards so it picks up the new skill.

If you work on this repo and want the skill to stay in sync with your
checkout, see [CONTRIBUTING.md](CONTRIBUTING.md) for a symlink setup.

## Installing

You need a working [Rust](https://rustup.rs) toolchain. Install straight
from this GitHub repo:

```sh
cargo install --git https://github.com/egel/changelog.git
```

That builds in release mode and puts the `changelog` binary on your `PATH`
(usually `~/.cargo/bin`). Check it worked:

```sh
changelog --help
```

To update later, run the same command again. Cargo reuses its local clone
and rebuilds from the latest commit on the default branch.

If you want to hack on the code instead, see
[CONTRIBUTING.md](CONTRIBUTING.md) for installing from a local checkout.

## Building

```sh
cargo build --release   # binary at target/release/changelog
cargo test              # unit + integration tests (insta snapshots)
```

## Working on tests

Integration tests are snapshot tests powered by
[insta](https://insta.rs). Each test compares its output against a committed
`.snap` file in `tests/snapshots/`, so those files are part of the repo.
Commit them whenever you intentionally change a test's expected output.

When a test fails, insta writes the new output next to the snapshot as
`<name>.snap.new` instead of failing silently. Review the diff, then either
accept it (replace the old snapshot, e.g. with `cargo insta accept` or by
moving the file over the `.snap`) or reject it (delete the file). Never
commit `.snap.new` files. They're pending reviews, not assertions.
