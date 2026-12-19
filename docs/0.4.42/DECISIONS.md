# Spandeck 0.4.42 decisions

This supplements the [project decisions](../../DECISIONS.md).

## Choosing a browser for agent sign-in (18 Dec 2026, issue #6)

The owner wants to approve a login in the browser on the machine where
the agent runs and return without carrying a code between devices.

- Claude Code can print a different link from the one it asks a browser
  to open. Keep both. For Claude Code and Codex on stations with browser
  support, set a browser launcher when the user has not chosen one.
  Accept only the expected provider and a local callback for that agent.
  A printed link on its own cannot authorize station navigation.
- An agent can offer a link for its own pane. Only the owner can read
  that offer or open a browser. Keep one request per pane in memory for
  ten minutes. New requests replace it. Station and pane listings carry
  only an opaque request ID. Normal terminal output remains terminal output.
- Start a blank browser in a fresh, disposable browser context. Wait for
  confirmation of that context before navigating. Omit callback queries
  and fragments from browser state and skip saving a restart address.
  Close on return, cancellation or timeout. The CLI decides if it succeeded.
- Offer device and manual completion, including for Antigravity’s Google
  login. Keep the user in charge of approval and entering any code.
  Remember only an optional choice per station and agent type on the device.

Guarantee: an agent can neither open the station sign-in window nor read
or drive it. The window does not share the normal station browser profile.

## Release preparation (issue #4)

CI prepares five platform packages in parallel with the checks. The release
workflow verifies the exact commit and checksums before signing. See the
[release decisions](../release/DECISIONS.md) for the fallback and the
operator checklist.

## Release checks on Windows and in Chromium (issues #7 and #8)

A Windows checkout left the optional user stage in the pair template
unexpanded. Normalize its line endings before filling in either variant.
Compare the path in the copy test using native path components. Check the
creation time of a still-live PID when verifying shutdown, because another
process may have reused it. Both Windows test commands must pass.

Browser input is queued. The delayed clipboard test now confirms that
Chrome has cleared the selection before finishing the previous cut.
The production clipboard behavior is unchanged.
