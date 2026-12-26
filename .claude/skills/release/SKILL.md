---
name: release
description: Release a new Blankey version. Bump the version on main, push a vX.Y.Z tag, and follow the Release workflow until installed apps get the update. Use when the user asks to release, ship, cut or publish a version, or asks why an installed Blankey finds no new version.
---

# Release

Installed apps update from `latest.json` on the latest published GitHub release. A release is built only when a
`vX.Y.Z` tag is pushed (`.github/workflows/release.yml`); merging a version bump alone ships nothing. When the user
asks to release, that is the go-ahead to commit the bump on main, push main, push the tag and re-run cancelled jobs.
The only thing to ask is the version number.

## 1. Read the state

The working tree must be clean; if it is not, stop and ask.

```
git fetch origin --tags --prune && git switch main && git pull --ff-only
last=$(git tag -l 'v*' --sort=-v:refname | head -1)
main_version=$(jq -r .version src-tauri/tauri.conf.json)
git tag --points-at HEAD -l 'v*'
git log --oneline "$last"..HEAD
sed -n '/^## Unreleased/,/^## [0-9]/p' CHANGELOG.md
```

Then exactly one of these applies:

- **HEAD already has a `v*` tag.** There is nothing new to release. Go to step 4 with that tag; it catches a release
  that is missing files.
- **`v$main_version` does not exist.** A bump was merged but never tagged. Release `$main_version` without a new bump.
  If `## Unreleased` has entries, move them into the `## $main_version` section, commit `Changelog: $main_version`,
  and push main. Then go to step 3.
- **Otherwise**, release a new version: step 2.

## 2. Bump

Propose a version from the commits since `$last`. Use AskUserQuestion with the minor and patch candidates, putting the
recommended one first. In each option's preview, show the changelog section it would publish. If the request already
names a version or says patch, minor or major, use that and do not ask.

Edit on main:

- `src-tauri/tauri.conf.json`: `"version"`
- `src-tauri/Cargo.toml`: `[package] version`
- `src-tauri/Cargo.lock`: run `cargo metadata --offline --format-version 1 > /dev/null` in `src-tauri`. It rewrites
  only the `blankey` entry. Do not edit the lock by hand; other crates share version numbers.
- `CHANGELOG.md`: rename `## Unreleased` to `## X.Y.Z`. That section becomes the release notes. If it is empty, write
  entries from the commits since `$last` in the file's style: user-facing, `Area: what changed for the user`, wrapped
  at 120 columns.

`git diff --stat` must show those four files and nothing else. Commit `Release X.Y.Z` and run `git push origin main`.

## 3. Tag

```
[ "$(git show HEAD:src-tauri/tauri.conf.json | jq -r .version)" = "X.Y.Z" ] || echo "version mismatch"
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || echo "HEAD is not origin/main"
git tag vX.Y.Z HEAD && git push origin vX.Y.Z
```

Use a lightweight tag on main, as with the earlier releases. The workflow's `version` job fails straight away if the
tag does not match `tauri.conf.json`.

## 4. See it through

```
run=$(gh run list --workflow release.yml --branch vX.Y.Z --limit 1 --json databaseId --jq '.[0].databaseId')
gh run watch "$run" --exit-status --interval 60
```

Run the watch in the background; a release takes about 40 minutes. The workflow builds into a draft and publishes the
draft only after everything is uploaded. Until then the previous version stays latest, and nobody is affected.

The release is done only when all three of these hold:

- Every job concluded `success`: `gh run view "$run" --json jobs --jq '.jobs[] | "\(.name): \(.conclusion)"'`
- `gh release view vX.Y.Z --json isDraft,assets` shows a published release (`isDraft` false) with
  `Blankey_X.Y.Z_aarch64.dmg`, `Blankey_aarch64.app.tar.gz(.sig)`, `Blankey_X.Y.Z_x64.dmg`,
  `Blankey_x86_64.app.tar.gz(.sig)`, `Blankey_X.Y.Z_x64-setup.exe(.sig)`,
  `Blankey_X.Y.Z_x64_en-US.msi(.sig)`, two `.deb`, two `.rpm`, `THIRD_PARTY_LICENSES.html` and `latest.json`.
- `curl -sL https://github.com/islavov/blankey/releases/latest/download/latest.json | jq -r .version` prints `X.Y.Z`.
  This is the file installed apps read.

When a job is cancelled, check why with
`gh api repos/islavov/blankey/check-runs/<job databaseId>/annotations --jq '.[].message'`. If GitHub had no macOS
arm64 runner ("The job was not acquired by Runner ... after multiple attempts"), the job is cancelled after 15 minutes.
Re-run with `gh run rerun "$run" --failed`, which re-runs the cancelled jobs and `upload` into the same release, then
watch again. For a real build or test failure, show the failing step (`gh run view "$run" --log-failed | tail -80`) and
stop; do not re-run blindly.

Finish by telling the user the version, whether every installer and `latest.json` are on the release, and the version
the served `latest.json` reports.
