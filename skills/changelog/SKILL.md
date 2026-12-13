---
name: changelog
description: Use when the user wants to generate, update, or release a CHANGELOG.md with the `changelog` CLI, or asks what changed between git tags, or wants a semver version bump suggestion. Covers init, generating sections, --in-place, --release, and `changelog suggest`.
---

# Changelog tool

`changelog` is a Rust CLI that turns git commits between tags into a
[Keep a Changelog](https://keepachangelog.com/en/1.0.0/) formatted
`CHANGELOG.md`. It sorts commits by Conventional Commit type, groups commits
that share a scope under one bullet, and skips noise commits (`chore`, `docs`,
`ci`, `test`, `style`, `build`).

The tool works entirely from git tags. If the repo has no tags, or the user
hasn't tagged a release, the changelog can only see commits since the last
tag. Make sure a tag exists and is pushed before expecting history to show
up.

## Setup (first time on a repo)

Scaffold the file, then pre-fill it from existing history:

```sh
changelog init --with-history
```

`init` refuses to overwrite an existing CHANGELOG.md. Add `--force` only if
the user has confirmed they want to lose the current one.

## Generating changelog content

```sh
changelog                             # latest tag -> HEAD, prints [Unreleased]
changelog --from v1.2.0 --to v1.3.0   # explicit tag range
changelog --all                       # full history, one section per tag
```

The command prints to stdout. Pipe it into a file only for a first save;
after that, prefer `--in-place` so existing content is preserved.

## Updating the real CHANGELOG.md

`--in-place` splices the generated section into the existing file instead of
printing to stdout:

```sh
changelog --in-place                # update [Unreleased]
changelog --in-place --dry-run      # preview without writing
changelog --in-place --release 1.0.0
```

`--release <version>` renames the current `[Unreleased]` section to
`[version] - today's date` and leaves a fresh empty `[Unreleased]` above it.

## Release flow

The usual loop when the user asks to "cut a release":

```sh
changelog suggest                     # feat -> minor, fix -> patch, breaking -> major
changelog --in-place --release <suggested-version>
git tag v<version> && git push --tags
```

Run `changelog suggest` first and tell the user the recommendation; let them
confirm the version before tagging. Tagging is a git operation the tool does
not do itself, so it has to happen as a separate step.

## Fixing things up after the fact

- Regenerate one range: `changelog --from <tag> --to <tag>`
- Rebuild everything: `changelog --all`
- If a release was tagged wrong, fix the CHANGELOG.md by hand or rerun with
  the corrected range.

## Configuration (`.changelogrc.toml`, optional)

Two knobs, both usually unnecessary:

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

Only reach for this when the user's commit style doesn't map cleanly onto
Conventional Commits.

## Things to know

- Commits that don't follow Conventional Commits land in `Uncategorized`.
  If a changelog is full of Uncategorized entries, the commits are the
  problem, not the tool.
- `feat!` and `BREAKING CHANGE:` footers get a `**BREAKING:**` marker.
- The changelog is only as good as the tags: no tag since the last release
  means no new commits to show.
