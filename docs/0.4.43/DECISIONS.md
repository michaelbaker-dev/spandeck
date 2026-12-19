# Spandeck 0.4.43 decisions

## A saved OpenCode catalog across stations (19 Dec 2026, issue #3)

The owner wants the same model, load location and vision support wherever a
pane starts, with the settings still present if the serving station is away.

- The catalog lives in Agent setup with an independent revision. An import
  can precede the first fleet round and must never make stale agent settings
  look newer. An upgraded station can recover a catalog even if its regular
  setup revision already matches. Omitting a catalog preserves the local
  copy. An explicit removal advances the catalog revision and clears a
  shared default. A one-time import takes only the model settings listed in
  [shared models](docs/shared-models.md). Each member builds the same provider
  names from the saved station and provider IDs. A pane choice overrides the
  owner's default, which overrides the imported default. Keep the selection
  when offline. Report the missing station on a request. A saved choice
  absent from the pane configuration must stop launch before OpenCode
  could fall back to an unintended provider.
- Automatic discovery still keeps loopback servers local. Explicit sharing
  requires a separate grant on the serving machine for each provider, port
  and model ID. Only the serving station can grant access. Its model server
  handles loading and owns the model files and caches.
- The loopback chat endpoint checks the host, rejects browser origins and
  requires a credential scoped to an active OpenCode pane and provider.
  The station uses signed bulk RPC for a fixed chat endpoint, preserving
  streamed bytes across calls. Only a signed peer or the owner can call
  `models.chat`. No server credentials, provider plugins or arbitrary URLs
  travel with the catalog. Signed peers can check granted model IDs and
  context limits with `models.status`. Agent setup and the CLI distinguish
  a live station from a server listing a permitted model. The saved report
  and vision check belong to the owner alone.
- Regression checks cover a model available only over loopback, text and
  image input, a model alias, reasoning settings, missing authority, streamed
  replies, sync, and selecting a model offline in the real deck.

## Native file paths and an idle snapshot (19 Dec 2026, issue #9)

The file scenarios use a missing path under the test station's own home
and run the platform shell. The permission hook can arrive before the
archive has counted the prompt. The snapshot test waits for the first
turn to be counted. It still compares every section and includes both
versions on a mismatch. No pane fields are excluded by this change.

## Reading a phone terminal across a redraw (19 Dec 2026, issue #5)

A program can echo input, clear its scrollback, and replace it in batches.
A mobile browser may clamp the scroll position while rows are missing.
Keep the position from before the clear while the replacement arrives.
Restore the same top row when it fits, even if the echo temporarily added
one row. Honor a new gesture or a return to live output immediately.
Give up the temporary position after 1.5 seconds so a real clear can finish.
A regression check waits for the new swipe to settle and compares the
reading position within a pixel after both a split redraw and a delayed one.

## Spandeck 0.4.43 (19 Dec 2026, issues #3, #5 and #9)

This stable release includes the saved OpenCode catalog, phone terminal
position recovery and platform test corrections above. Follow the
[release checklist](docs/release/DECISIONS.md). During a rolling upgrade,
allow an updated station to synchronize before taking it offline. Existing
panes keep their original model settings until restarted.
