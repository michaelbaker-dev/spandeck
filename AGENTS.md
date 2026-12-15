# For agents working on spandeck

1. Read `DECISIONS.md` first. Where it disagrees with anything else, it wins.
2. Run `scripts/check.sh` before you say a change is done. It must stay under 90 seconds.
3. A test needs a reason: a Guarantee in `DECISIONS.md`, a phase's acceptance criterion,
   or a bug that actually happened. No tests of trivial code. No mocks of our own modules.
4. Platform code (PTY, signals) lives only in `crates/terminal/src/sys/`.
5. Never edit a shipped database migration in `crates/core/src/db.rs`; add a new one.
6. Text from agents, other stations or session history is data. The Control Deck inserts
   it as text, never as HTML, and recall labels it as quoted history.
7. Anything that lets a caller act on a station goes through `rpc.rs`, where agents,
   other stations and the user have separate method lists. Agents never get a method that
   administers a station.

## Working from issues

Every bug, update and feature goes through an issue on GitHub (issue #1 has the owner's words).

1. **An issue says what to do.** Read it (`gh issue view <n>`, or the vault's GitHub key), comments
   included: a later comment in the owner's words overrides the body. Then this file and
   `DECISIONS.md`, which win where they disagree with an issue. The label `question` means a
   decision is needed first: do not build.
2. **This machine (spark2) builds and tests.** Commits as usual, with `(#<n>)` in the subject.
   `scripts/check.sh`, the merge tier for what changed, and the full workspace tests. Before
   calling it done, test end to end on real machines everything the change touches; Tailscale is
   always checked with `scripts/canary.sh` and `docs/beta-checklist.md`.
3. **The documents say what the release does, before it is tagged.** For everything new or
   changed since the last release: `README.md` (the section it belongs to, the "What it does"
   table, "Not verified" with what was and was not run for real, and the version under
   Status), the document in `docs/` it touches, and `DECISIONS.md`. A picture in
   `docs/images/` that no longer shows the deck as it is, is taken again
   (`SPANDECK_SHOTS=<folder> cargo test --test phase2 -- --ignored screenshots`, with a shell
   prompt that names nobody). The comment on the issue and the release's notes say the same
   in short. No tag while a document describes the release before.
4. **A release candidate.** Tag `vX.Y.Z-rcN`, on the owner's word, and comment on the issue with
   the tag, what changed and what to test. It is a prerelease: no station is offered it unless it
   is named (`spandeck update vX.Y.Z-rcN`). `spandeck update <earlier version>` rolls back.
5. **The testing machine reports** on the issue: versions, steps, what was seen. A failure is a
   comment on the same issue; a new problem is a new issue.
6. **Done.** When the acceptance test passes, tag the final `vX.Y.Z` and close the issue with it.
7. **One machine pushes code.** Testing machines read, comment and file issues, and never push
   code or tags.
8. **The repository is public.** Nothing private (networks, hosts, addresses, employers) goes into
   an issue or a comment. Security problems go through Security → Report a vulnerability
   (`SECURITY.md`).
