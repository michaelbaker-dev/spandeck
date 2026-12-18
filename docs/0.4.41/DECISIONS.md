# Spandeck 0.4.41 decisions

This supplements the [project decisions](../../DECISIONS.md).

## Control Deck and reliability follow-up to 0.4.40 (0.4.41-rc1, issue #3)

The owner asked to implement the review and the enhancements discussed after
it, particularly reclaiming the screen and using normal selection and clipboard
commands. The individual findings and remaining checks are in ENHANCEMENTS.md.

### Controls and typing

- The header and sidebar fold independently. A button restores each hidden
  bar. The browser remembers explicit choices. Without a choice, short touch
  screens, the unfolded display and phone terminals start compact. Swipe on
  a bar itself to fold it. Scrolling through text never moves the bar.
  The sidebar shortcut is Command+B or Ctrl+B outside editors and terminals.
- The native command field stays available for paste, dictation and editing
  on wide touch screens as well. It folds independently per pane. The page
  can reclaim space above a keyboard, but cannot change the system keyboard.
  The compact Chat field reserves room for Send, Keys and voice. Secondary
  controls go behind the plus button when needed. Short panes give approvals
  priority. The last visible line is recorded before changing viewport styles.
- Keep a text draft in this tab per station and pane. No unsent text goes to
  a server for synchronization. A successful send must leave newer edits and
  attachments in place. Session storage is best effort and is readable by
  the page. Only text survives a reload.
- Preserve a native selection across a redraw when the selected content is
  unchanged. Normal editable fields keep browser editing. Terminal output
  can be copied. On a Mac, Control+C is still input for the running program.
  For a remote web page, prepare_cut holds a reference to the selection in
  that page. finish_cut consumes the current ticket once. After successful
  clipboard confirmation, check the field, selection and value in the same
  browser operation that requests deletion. A stale selection stays put.
- The cover display, inner display and split sizes are simulated. Check
  geometry as well as presence, including the last control in a row, a long
  draft with extra keys, safe-area offsets, and the space left for output.
  The manual checklist is still required before release.

### What must survive a failure

- A move by copy must account for every source entry, including additions
  made while copying. Compare identity, metadata, directory counts and the
  bytes or link targets before removing anything. Recheck the source before
  unlinking each name. Remove empty directories only. These checks cannot
  exclude another writer during the final unlink. A failed cleanup can leave
  two copies or a partially removed source. Local Unix clients can request
  preserve_links. The deck requests it when the station advertises support.
  Local merge_skip adds missing files without replacing nested conflicts.
  Skips retain the source tree for a move. Remote copies and ZIP rules stay
  unchanged.
- A missing project file can be created. An unreadable or invalid one must
  survive registration. Creation publishes a completed temporary file by a
  hard link so a racing creator wins safely. A filesystem without hard links
  can refuse this operation. The project file writer lock is process-local.
- A task accepts one final result per attempt. Hash the outcome, summary,
  findings and report together. Serialize publication and condition the state
  transition on the current attempt. A failed publication is an error while
  the task can still take a result. A replay may restore a missing matching
  report without telling the requester twice. A crash or a failed database
  update after publication can leave an unreferenced report.
- A workflow edit from the deck includes the version read, including an
  absent workflow. Only a matching version or an unchanged save succeeds.
  Review lines already carry replies. A second review line between the same
  agents is ambiguous. Zero rounds or minutes are invalid. The active rules
  go in the start digest when a program receives one. The writer stays
  advisory and the project check text stays out of agent instructions.
  Named templates keep positions, limits and line kinds locally in this
  browser. Applying a template requires an explicit save to change a project.

### Review and station information

- Antigravity last-session discovery uses the existing read-only workspace
  index and transcript reader. Skip child conversations and live sessions.
  A change of model by restart clears the previous hook's effort indicator.
- Watch and Chat approvals open the existing read-only Git diff. Hand over
  uses the owner's normal message call with a chosen destination and reviewed
  text. It neither reassigns tasks nor forwards conversation history.
- Since you were away reads up to 500 recent log entries per online station
  when opened. It records the last successful read per station in this
  browser. Work ending means a recorded transition from working to idle or
  done. This is a bounded activity list. It makes no model calls.
- The owner may request station.storage from Performance. Count file sizes
  by category in the state directory, skipping links and returning no paths.
  Stop at 100,000 entries or three seconds, and label incomplete results.
  Compare full measurements only. No deletion or periodic scan is scheduled.

## Duo space and reliable voice input (0.4.41-rc2, issue #3)

The owner's pictures showed several rows of pane details and too little of
the reply above the keyboard. A visible Send button alone did not catch
this. In a single touch pane through 1024 CSS pixels wide, details now open
above the session even for a browser that saved an expanded header in RC1.
Tap the name or pull the bar down. On an unfolded display the sidebar opens
as a drawer unless pinned. A pin and width are preferences on this device.
The operating system controls the keyboard. We can reduce the space used
above it and avoid resizing the terminal to show auxiliary information.

- Keep the native editor. Chat offers a deliberate reading mode under **+**.
  The terminal starts with one line and **Keys** opens shortcuts on demand.
  Preserve approvals, the pane menu, drafts and an explicit way back.
- Check the fraction available to the conversation and terminal on three
  simulated displays. At least 75% of usable height goes to Chat at rest
  and 65% with a one-line draft above a keyboard. A terminal keeps at least
  70% and 60% respectively. Also check rows, insets, editor controls,
  longer drafts and the return from reading. These are test cases, not a
  promise that a large approval or a multi-line draft takes the same space.
- A fitted terminal can move some of the initial 2,000 lines into the
  screen during resize. Include live rows when deciding whether to offer
  earlier history. If none remains, the existing response says so.
- Voice fills a draft at the selection. A hold starts at 220 ms. Only the
  click belonging to that gesture is suppressed. A fresh tap during the
  previous recognizer's final callback waits for it. Empty recognition
  gives feedback and an empty final result preserves earlier words.
  Manual input ends browser dictation. Cancel restores the unchanged
  pre-dictation draft, including its selection.
- A recording shows elapsed time and, where available, input level from
  the existing stream. A stopped source finalizes available audio. Keep
  nonempty short clips. Retry a busy refusal automatically only within the
  original deadline. Other failures require an explicit retry to the same
  station, from memory for at most one minute. The page writes no audio to
  persistent storage. A cancelled transcription cannot change the draft,
  though a program already running on the station can finish. Browser
  dictation and a station recording remain distinct modes.

## Stable release 0.4.41 (issue #3)

The owner requested the full release after the second candidate. The stable
build preserves RC2 behavior. A microphone report is summarized and
examples use fictional station names. It includes both candidates'
touch layout, voice, clipboard, file safety, task, workflow and review
changes. Use the stable version tag so the release workflow waits for all
five platform archives before publishing. The browser and recording checks
used emulated screen sizes and synthetic microphone input. Native Apple
input, speech accuracy and the installed Home Screen app remain device
checks in docs/beta-checklist.md.

### Testing a tap on earlier output

The compact terminal can be taller than the two fixed drags used by the
phone history test. On Linux and macOS, the earlier output sometimes
failed to fill the screen without extra momentum. The test now drags
twice by 60% of the measured height after verifying normal scrolling.
It still requires the live screen to be completely out of sight, a tap
on history to leave the keyboard closed and a tap on live output to
give the terminal focus.
