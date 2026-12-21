# Spandeck 0.4.46 decisions

## First Codex launch (20 Dec 2026, issue #14)

The default Codex installer can offer to open a session before Spandeck
has passed the pane's approval mode, model and MCP settings. Accepting
that offer leaves the configured launch waiting until the session exits.

Set `CODEX_NON_INTERACTIVE=1` only for the vendor's shell or PowerShell
installer. This skips its interactive prompts. Let the station check the
installed program and start Codex once with the usual pane arguments.
Keep custom install commands and other agents unchanged.

The owner still chooses the approval mode. **Review for itself** keeps
the workspace sandbox and allows Codex to ask about potentially unsafe
actions. In an existing installer-started session, opening `/permissions`
and choosing **Approve for me** changes approval behavior. The other
launch settings take effect on the next start through Spandeck.

## Reused station names (21 Dec 2026, issue #15)

The local station is absent from its own list of peers. At startup,
before serving the deck, remove a saved redirect from the station's
exact current name if following the chain would send it elsewhere.
Keep later redirects and valid names that lead back here. Apply the
same rule when merging rename history from the fleet. A correction
does not rename a station, move its messages or restart a pane.

For another station, use the existing two-minute clock allowance and
require a verified reply under the reused name before saving a repair.
Retire the conflicting pair and earlier entries pointing to that pair's
former name, as for live resolution. This keeps the correction when
the observer restarts while its peer is away.

The deck prefers the serving station and exact online names over
conflicting former names. Older bookmarks still follow genuine renames.

## Stable release (21 Dec 2026, issues #14 and #15)

Follow the [release checklist](../release/DECISIONS.md). Update stations
that remember old names, the station serving the deck and stations that
install Codex. Reload the deck. Existing Codex conversations keep their
current settings. Roll back with `spandeck update v0.4.45`.
