# Merging

From an open pull request to a merged, released and packaged version. What CI runs is in
`open-pr.md`; this file holds the steps around a merge and what has gone wrong.

## Before merging

- **Bound every wait on checks.** A check can stay `pending` in `gh pr checks` (and `IN_PROGRESS` in
  `statusCheckRollup`) after its job finished, so `gh pr checks --watch` hangs. When the run reads
  `completed` and one check is still pending, read the job directly
  (`gh api repos/jwh3times/RaceEngineerOverlays/actions/jobs/<id>`): merge when it has a `conclusion` of
  success and the PR's `mergeStateStatus` is `CLEAN`.
- **`BLOCKED` with every check green is usually a new CodeQL alert.** The `main` ruleset blocks a
  merge on any new alert (errors and warnings, or medium security severity and up), and neither
  `gh pr view` nor GraphQL says why. Query the PR's head ref, not its merge ref:
  `gh api "repos/jwh3times/RaceEngineerOverlays/code-scanning/alerts?ref=refs/pull/<N>/head&state=open"`,
  and read the `CodeQL` check run's summary ("1 new alert…"). A job with no `permissions:` of its
  own, in a workflow with no top-level block, raises `actions/missing-workflow-permissions`; both
  workflows set one, so a new workflow needs it too.
- **No `CodeQL` check on the head at all also blocks**, as on a PR opened before CodeQL default
  setup was configured. Closing and reopening the PR does not start an analysis; a new commit does
  (`git commit --allow-empty`).
- **The `rust` job runs on `windows-latest`** and takes longer than the ubuntu jobs; a cold cache
  (a `Cargo.lock` change) adds a few minutes. It is the only job that builds the workspace.

## Merging several PRs

`main` requires branches up to date, and auto-merge is disabled for the repository (`--auto` is
refused). Once one PR merges, the next shows `BEHIND`: `gh pr update-branch <n>`, poll
`mergeStateStatus` until `CLEAN`, then `gh pr merge <n> --merge`.

- **PRs merge in any order.** No branch names a version or edits `CHANGELOG.md`: each writes its
  own `changelog.d/<branch-slug>.md` fragment
  ([ADR 0001](../adr/0001-stamp-changelog-on-tag.md)), so open PRs don't collide over the changelog.
- **Wait for the stamp before updating the next branch.** About a minute after each merge, the
  release workflow's `tag` job pushes a `chore(release): v<x.y.z> [skip ci]` commit that moves
  `main` again. Run `gh pr update-branch` after that, or the branch needs a second update and a
  second CI run.

## After the merge

**Find the release run by commit.** Select the `Release` run whose `headSha` is the merge commit
(`gh run list --workflow release.yml --json databaseId,headSha,status,conclusion`); right after a
merge, `--limit 1` can return the previous one. Its `tag` job stamps the merge's section into
`CHANGELOG.md`, deletes its fragment, pushes the stamp commit as the release App's bot, tags the
merge commit and creates the GitHub Release. Confirm with `git tag --points-at <merge commit>`: the
tag is on the merge, not on `main`'s new tip. A run whose stamp found `main` moved ends green with a
notice and skips `package`; the next merge's run releases and packages both.

**A `tag` job that fails at "Create release App token"** with a 401, "A JSON web token could not be
decoded", was refused the release App's key: the `RELEASE_APP_PRIVATE_KEY` secret in the `release`
environment no longer matches a key the App holds (it happened on 2026-12-18, hours after the same
secret had released v0.1.60, and a new key cleared it). The owner generates a new private
key in the App's settings and stores it with
`gh secret set RELEASE_APP_PRIVATE_KEY --env release -R jwh3times/RaceEngineerOverlays < <key.pem>`,
then re-runs the run's failed jobs (`gh run rerun <run id> --failed`), which tags, stamps and
packages the merge as usual.

**Then the `package` job** builds each released tag on Windows from the tag itself and uploads
`race-engineer-overlays-v<x.y.z>-windows-x64.zip` and `SHA256SUMS.txt` to its Release. Confirm with
`gh release view v<x.y.z> --json assets --jq '.assets[].name'`. Its "The binaries report the tag"
step fails when `reo --version` or `reo-app --version` does not print the tag's version, which
means the version stamping (`scripts/check-cargo-version.mjs --set`) did not reach the build, or,
for the windowless `reo-app`, that its output was not captured. Its "Package and upload" step
fails before uploading when the zip lacks `reo-app.exe`, `reo.exe`, `README.md`, `LICENSE`,
`SECURITY.md` or `RELEASE-NOTES.md`; the step's log lists the zip's entries. A failed `package`
job leaves the Release without its zip: re-run that job; `--clobber` replaces any partial upload.

**Tags are permanent.** The `Version tags` ruleset blocks updating or deleting any `refs/tags/v*`
tag, with no bypass actor (`gh api repos/jwh3times/RaceEngineerOverlays/rulesets/<id>`, the id from
`gh api repos/jwh3times/RaceEngineerOverlays/rulesets`), so a mis-stamped tag can't be moved or deleted.

**The stamp commit runs no workflow.** Its `[skip ci]` keeps CI and `Release` off it, so its CodeQL
analysis is the only run it shows.

**The merge deploys the landing site.** Cloudflare's Workers Builds builds each push to `main`
and deploys `site/` to the `race-engineer-overlays` Worker, reporting a check on the merge commit
(`Deploys`, below; `site/README.md`, "Deploying"). The site reads the latest release from GitHub
as it loads, so a release needs no deploy of its own.

## `CHANGELOG.md`

No branch writes its sections: the release workflow stamps each merge's section, and the changelog
check fails a branch that adds, removes or renumbers a section or adds entries to `Unreleased`.

## Release workflow

`release.yml`

## Deploys

- `check: Workers Builds: race-engineer-overlays`, on the merge commit: Cloudflare's Workers
  Builds deploys the landing site from `main` (`site/README.md`, "Deploying"). Its build watch path
  is `*`, so every merge deploys, whether or not it touches `site/`.
