---
description: Bump the version, update the changelog, commit, tag, and push a release
---

Prepare and publish a release to GitHub.

Requested release: $ARGUMENTS

Current version:
!`rg -n '^version = ' Cargo.toml | head -1`

Recent tags:
!`git tag --sort=-v:refname | head -5`

Commits since the latest tag:
!`git log --oneline "$(git describe --tags --abbrev=0)..HEAD" | head -80`

1. Start from a clean working tree. Run `git status --short`; if unrelated
   changes are present, stop and ask before going further.
2. Determine the next version:
   - If `$ARGUMENTS` is `patch`, `minor`, `major`, or an explicit `X.Y.Z`,
     use that.
   - Otherwise default to a minor bump.
   - Stop if a `vX.Y.Z` tag already exists.
3. Bump `version` in `Cargo.toml`, then run `cargo build` so `Cargo.lock`
   records the new package version. Confirm both files show the new version.
4. Update `CHANGELOG.md` without rewriting earlier releases:
   - Add a new `## X.Y.Z - YYYY-MM-DD` section after the intro and before the
     previous release.
   - Summarize user-visible changes since the previous tag, grouped under
     short `###` headings.
   - Do not list commits one by one and do not modify old version sections.
   - group by type, fix, feat, docs, etc
5. Run and inspect:
   - `cargo fmt --check`
   - `cargo build`
   - `cargo test`
   - `git diff --check`
   Fix any new failures or warnings before continuing.
6. Stage only the release files:
   `git add Cargo.toml Cargo.lock CHANGELOG.md`
   If another release file changed, stage it explicitly by name. Never use
   `git add -A` or `git add .`.
7. Commit the staged changes.
8. After the commit exists, create an annotated tag:
   `git tag -a vX.Y.Z -m "Release X.Y.Z"`
9. Verify that `HEAD` and `vX.Y.Z` point to the same commit, the tag annotation
   exists, and the working tree is clean.
10. Push the release commit and annotated tag to GitHub so the tag-triggered
    Release Binaries and Publish Docker image workflows start:
    `git push gh HEAD`
    `git push gh vX.Y.Z`
11. Verify the remote tag with `git ls-remote --tags gh vX.Y.Z`, then report the
    version, commit hash, tag, test result, and that the commit and tag were
    pushed to GitHub.
