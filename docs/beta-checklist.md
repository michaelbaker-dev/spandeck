# Manual checklist for a beta (ten minutes)

Things automation checks poorly. Run on the fleet after `scripts/check.sh` and
`scripts/canary.sh` pass.

- [ ] Mouse: click to focus, drag to resize, right-click menus feel right
- [ ] Phone: status, blockers, an approval and a stop all work
- [ ] Zoom from fleet to station to pane and back
- [ ] An agent running before the update is still running after it (`spandeck upgrade`)
- [ ] One delegated task with a review loop completes end to end
- [ ] `spandeck doctor` is clean on every station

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
