# Manual checklist for a beta (ten minutes)

Things automation checks poorly. Run on the fleet after `scripts/check.sh` and
`scripts/canary.sh` pass.

- [ ] Mouse: click to focus, drag to resize, right-click menus feel right
- [ ] Phone: status, blockers, an approval and a stop all work
- [ ] Zoom from fleet to station to pane and back
- [ ] An agent running before the update is still running after it (`spandeck upgrade`)
- [ ] One delegated task with a review loop completes end to end
- [ ] `spandeck doctor` is clean on every station

## Large Chat attachments (0.4.47, issue #16)

- [ ] On an iPhone, open Chat and pick a video over 64 MB from Photo
  Library using **+**. Check speed, progress, visible cancellation with
  the keyboard open and disabled Send during the upload.
- [ ] Cancel, reselect, interrupt the network and reconnect. Check that
  Retry preserves the draft and only one complete file arrives on Send.
  Compare the original and received bytes when the picker gives the
  original file. Repeat via another station. Check the tile after reload.
- [ ] With an older destination, check that Chat offers the 64 MB limit
  and explains how to update or use Files.

## Reused station names (0.4.46, issue #15)

- [ ] On a station whose own name previously opened an offline station,
  open two panes from its sidebar and reload each link. Check the
  station name and visible composer in Chat, then switch to Terminal.
- [ ] Open the same links from another station. After it sees the
  reclaimed name, restart that second station with the first offline.
  Check that the links still identify the right station. Check a valid
  old bookmark after renaming a test station and renaming it back.

## First Codex launch (0.4.46, issue #14)

- [ ] On clean Unix and Windows test accounts without Codex, set
  **Review for itself** in Agent setup and open a Codex pane. Expect
  one session, no installer launch question and **Approve for me**
  selected in `/permissions`. Check the Spandeck connection in `/mcp`.
- [ ] Repeat with on-request approval in a separate clean account.
  Verify the selected mode survives installation and exiting Codex
  ends the pane without opening a second session.

## Automatic discovery (0.4.45, issue #12)

- [ ] With a model server listening only on the serving station's Tailscale
  address, add a model. Wait for discovery and check the list from a
  second station. Confirm the model, image flag and context size in a
  newly started OpenCode pane. Check that a model served only on
  localhost stays unavailable to other stations through discovery.

## OpenCode in Chat (0.4.45, issue #11)

- [ ] In a new pane on a phone, open **Model** and filter by provider.
  Find a model below the first screen. Check the default for new panes.
- [ ] Resume a test conversation saved under a removed provider. Open
  `/model`, check the old ID and choose a replacement. Confirm the provider
  and any variant in Terminal. Send a message, restart and verify the same
  conversation, the new selection and the unchanged Agent setup default.

## Codex in Chat (0.4.44, issue #10)

- [ ] On a phone, check a Codex reply that used memory. Verify its last
  sentence in Chat, expanded text, Copy and Read aloud.
- [ ] Scroll back in Codex until **Back to bottom** appears. Check for
  a false question and try Send. Verify the draft stays in the box.
  Return to the latest line and send it once. Confirm one new message.
- [ ] Open, close and reopen a real prompt. Check the same question
  and keys appear each time and Send cannot answer the prompt.

## Phone terminal and saved models (0.4.43)

- [ ] While reading earlier terminal output, let a program clear and redraw
  its scrollback in two batches. Check the reading position, scroll again
  during a redraw, and check that **New output** returns to the live prompt.
- [ ] Check **Agent setup** against `spandeck models` on a second station.
  Try an image model and an unavailable model. Restart the test station
  offline and verify the catalog and selection. Use a disposable fleet
  for removal and mixed-version tests.

## Agent sign-in (0.4.42, issue #6)

- [ ] On a test account, open a new Claude Code pane and request sign-in.
  From a second device, choose the station. Verify the provider’s origin,
  approve, check the CLI result and confirm the temporary pane disappears.
  Repeat with Codex. Try a remote station through the fleet.
- [ ] Repeat from the phone, Duo cover and inner screens and a Mac. Try
  the keyboard, rotation, **Back to agent**, cancellation and a second
  attempt. Check that a normal browser pane keeps its original cookies.
- [ ] Try Claude’s printed fallback, a Codex device code and Antigravity’s
  Google link on this device. Check that manual paste reaches the right
  pane. When remembered, the choice should move to the top for this agent
  and station only. Check that an expired request cannot open a browser.
- [ ] Try an existing custom `BROWSER` and a station without a working
  browser. Keep sign-in URLs, codes and browser images out of reports.

## 0.4.41 changes to check on devices

- [ ] Open the installed deck and Safari on the cover and inner screens.
  Rotate both ways. Check the top and side cutouts and the bottom edge,
  with and without the keyboard. Compare the last visible reply and the
  terminal cursor. Tap the pane name, then dismiss details by swiping its
  title up. On the inner screen open, pin, resize and close the sidebar.
- [ ] Hide the message box from **+**, then tap **Write** to recover a draft.
  Open **Keys** and try Esc, arrows and Paste. Open a large terminal history
  again and fetch **Earlier output**.
- [ ] In Chat and Terminal, select a word in a harmless draft, dictate a
  replacement and check the text on either side. Try tap, hold, release,
  immediate restart and cancel. Check that nothing was sent to the agent.
  Repeat with a delayed permission prompt and with permission denied.
- [ ] On a test station configured for speech, check the timer and input
  meter. Interrupt the microphone, switch apps, return and try **Retry**
  if offered. Test the one-minute limit, an unavailable transcriber and a
  slow reply followed by cancellation. Verify recovery or an explanation.

- [ ] On a Mac, click and drag in a reply, wait for a refresh, then press
  ⌘C. Select a word in the message field, paste over it with ⌘V, cut it with
  ⌘X and undo. Repeat with a terminal selection and a web form. Refuse
  clipboard access and check that Cut leaves the web form unchanged.
- [ ] On both phone displays, rotate and change split width with a draft and
  the keyboard up. Check the recipient, last reply, Send, Keys and the
  approval actions. Check the safe area in Safari and from the Home Screen.
- [ ] Swipe the header up and down, close the sidebar and reopen it. Try
  dictation and the command editor, then open a mixed layout in landscape.
  Check the first file row, Select, Cut, Rename, Delete, More and the map.
- [ ] On disposable folders on two volumes, move a tree with relative and
  broken links. Test a nested name collision and a file edited during copy.
- [ ] With an Antigravity test account, resume an idle conversation and
  confirm the starting folder and identity. Keep another conversation live.
