# Preparing a release alongside CI

[Issue #4](https://github.com/michaelbaker-dev/spandeck/issues/4) covers the
release workflow. Building 0.4.41 after tagging took 20 minutes and eight
seconds. The Windows job spent almost eleven minutes compiling its tests
before starting the production build. None of the five builds restored a
Rust cache.

## What runs when

- A push to `main` prepares packages if the workspace version has no matching
  tag. Changes to the release pipeline also exercise packaging. Ordinary
  edits after release and pull requests skip these extra builds.
- The four release test jobs run alongside the five optimized builds and
  normal CI. Linux runs the handoff checks on both architectures. Apple
  silicon runs them on macOS and cross-compiles the Intel build. Windows
  runs the terminal, pane host, station and upgrade tests.
- Main saves separate Rust caches for each production target. The macOS
  and Windows release tests read their corresponding CI caches. The Linux
  release tests use older Ubuntu runners and keep separate caches.
- CI retains the five package pairs for seven days. Only the latest
  successful push run for the exact tagged commit on this repository's
  `main` can supply the files. A missing or expired set triggers all builds
  and release tests from source. A broken download or checksum stops the
  run. Check that failure before retrying.
- Only a version tag matching Cargo.toml can sign and publish. Check all
  five archives and their matching SHA-256 files together before attesting
  and publishing. A hyphen in the version marks a prerelease.

## Operator checklist

1. Update the workspace version, lockfile and release documents. Push the
   final commit to `main` and wait for CI and security checks to pass.
2. To rehearse without publishing, run **Actions → release → Run workflow**
   on `main`. The selection step prints the CI run used or announces a
   fresh build. Check that all five archives verify and both attestation
   and publication are skipped.
3. With the owner's approval, tag that same commit. An early tag can start
   a separate build while preparation is still running. A tag that
   disagrees with the workspace version stops before compilation.
4. Check all ten release assets, verify the downloads and confirm that
   GitHub offers only stable versions as latest. Record the results on
   the issue. For the first release using this workflow, v0.4.42, record the time from
   tag to publication separately from the CI preparation time on issue #4.
