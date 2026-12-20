# Spandeck 0.4.45 decisions

## OpenCode model selection (20 Dec 2026, issue #11)

This revises the picker and pane startup decisions for OpenCode. A resumed
conversation can keep its own provider even after a change of startup model.
Chat shows the full station catalog, the saved provider/model ID and the
default for new panes. Matching by alias alone can select the wrong provider.

An explicit profile choice opens OpenCode's own picker in the same pane.
The station can type the listed display name only after recognizing the
empty model search and its shortcut row. Leave manual search available.
The owner confirms the provider and any variant. OpenCode saves the
selection on the next message. Spandeck leaves the conversation database
and fleet defaults untouched.

## Listener discovery (20 Dec 2026, issue #12)

Probe loopback and the serving station's own Tailscale IPv4 address
independently on each standard model port. A server can bind exclusively
to either address. If they advertise different models, keep separate
listings and make only the Tailscale listing usable from other stations.
Combine equivalent catalogs so one server appears once. Use oMLX's
reported model type and context size. Leave custom endpoint scope,
private sharing grants and saved profile defaults intact. A running
OpenCode process keeps its startup settings until restarted.

## Stable release (20 Dec 2026, issues #11 and #12)

Follow the [release checklist](../release/DECISIONS.md). Update the
station serving the models for discovery and the stations running
OpenCode and serving the deck for the picker. Wait for the catalog to
refresh before restarting an idle pane. Roll back with `spandeck update v0.4.44`.
