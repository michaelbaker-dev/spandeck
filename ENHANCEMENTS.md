# Enhancements log

What was found in a review of the Control Deck, what was said back, and what was done
about it. One row of the log per finding; a finding is closed with the release that fixed
it, or with the reason it was not done. `DECISIONS.md` still wins: nothing here is decided
until the owner says so, and a change that is made is written there as usual.

- **Source A**: Codex's UX audit of v0.4.39 (17 Dec 2026). 23 simulated screen sizes in
  Chromium and WebKit against a throwaway station: a folding phone's five configurations,
  two phone sizes, and desktop windows up to 1728×1117. No real device, and keyboard
  heights were simulated.
- **Source B**: Codex's second pass the same day, on usability: how much room is left to
  read, type and use a terminal.
- **Responses**: Claude, the same day, from reading the code. "Confirmed in code" means the
  cause was found in the source; "not checked" means the measurement is Codex's alone.
  Nothing was run on a device for these responses either.

Status words: `open` (nothing decided), `agreed` (worth doing, not started), `needs owner`
(a decision of the owner's comes first), `declined` (with the reason), `done vX.Y.Z`,
`done, released in X.Y.Z`, and `done, not released` (in the code on the building machine, in
no release yet).

**17 Dec 2026, the owner:** "fix everyone you agree with and every one you partly agree
with or would change slightly. hold off on ones you dont agree with." What was done for
each row is in its Status; what was decided in doing it is in `DECISIONS.md`, "What a
review of 0.4.39 found, and what was changed for it".

## The one cause behind several findings

The deck decides "phone or computer" by width alone: narrower than 760px is a phone
(`isPhone` in `app.js`, and 22 rules in `app.css`). A folding phone held open on its side is
wider than that, so it gets the computer's rules while still being used with a finger. That
one rule explains A-07 (font size changes on unfolding), A-09 (targets shrink to 16px),
B-05 (Return sends on one orientation and not another) and much of B-10. Fixing the rule
(ask whether the device is used by touch, and how much room there is, as two separate
questions) is worth more than fixing each symptom. It is also the largest single change
here and touches every screen, so it wants a plan of its own.

## Log

### Controls that cannot be reached

| Id | Finding (Codex) | Response (Claude) | Status |
|----|-----------------|-------------------|--------|
| A-01 | Menus run off the screen: a pane's menu has up to 25 actions, over 1,000px, and does not scroll. Restart, Kill and remove, and the role actions are cut off on every phone size and on desktop windows under about 900px tall. | Confirmed in code: `.menu` has no height limit and no scrolling, and `showMenu` only moves it up to 4px from the top. Small, certain fix: limit a menu to the room in sight and let it scroll. Grouping it or making it a sheet on a phone is a second step. | done, released in 0.4.40: a menu is as tall as the room in sight and scrolls inside itself |
| A-02 | Menus and dialog close buttons go under the notch and rounded corners. | Confirmed for menus (placed against the window's edge, not the safe area). Dialogs: sheets already keep clear at the top and left; the right edge in landscape is not checked. Fix with A-01. Needs a real phone to confirm. | done, released in 0.4.40: menus keep inside the room in sight; a sheet's head already kept clear of both side insets (checked in the style sheet); a dialog in the middle is now no wider than the room between the insets. None of it seen on a real phone: a desktop browser has no insets |
| A-03 | On the folding phone's outer screen, on its side, the composer and key row cover the whole terminal in a mixed layout. | Not checked. Believable: 368px of height and three fixed bars. Belongs with B-07 (landscape needs its own compact arrangement). | done, in 0.4.41-rc1. Compact mixed layouts reserve room for terminal output above the command editor. Tested at 594 × 368. |
| A-04 | Files covers half of Send (unfolded, on its side); at 800×600 it leaves 92px for the conversation. | Not checked. Agree with the remedy: where there is no room for both, Files takes the whole pane and gives it back when closed. | done, released in 0.4.40: where the pane beside Files would be under 300px, Files stands over that pane and gives it back when closed; decided by measuring the pane |
| A-05 | A Files pane in a layout starts below the screen on the outer screen on its side. | Not checked. A plain bug if so; reproduce first. | done, in 0.4.41-rc1. On the short cover screen, folder navigation shares a row with the path. The file list keeps room when selection actions open. |
| A-06 | With the keyboard up, Send is cut off or gone; approval cards collapse to strips. | See B-03 and B-08, which are the same two problems measured more carefully. | see B-03, B-08 and U-01 below |

### Readability and navigation

| Id | Finding (Codex) | Response (Claude) | Status |
|----|-----------------|-------------------|--------|
| A-10 | Watch on the outer screen on its side leaves 23px for the conversation. | Not checked. Watch's side column (agents, Workflow, Open buttons) is fixed. Agree with two tabs, Agents and Conversation, where it is short. | done, released in 0.4.40: two tabs, Agents and Conversation, where the Watch itself is under 340px tall and stacked. A folding phone's outer screen upright (382 by 580) is as it was |
| A-11 | A browser pane split on a phone on its side has a 16px address box. | Not checked. The bar's buttons do not shrink; the box takes what is left. Give the box a least width and let the buttons fold into the menu. | released in 0.4.40, not checked in a browser: the address box keeps 120px and takes its own row when the bar is short. Buttons do not fold into a menu |
| A-12 | Escape, Tab and the arrows run together in narrow panes. | Not checked. Likely in a layout's narrow pane, where the key row is a fixed grid of nine. | done, in 0.4.41-rc1. The key row scrolls horizontally and keeps a minimum width for each key. |
| A-13 | Pane headers in layouts overflow and hide the menu and Hide. | Partly done in v0.4.39 for the Chat header (name on its own line, switch and buttons under). The terminal's strip and Hide were not looked at. | done, in 0.4.41-rc1. The terminal strip scrolls with a pinned pane menu. The sidebar can be folded away. |
| A-14 | In the layout map, Add a pane and Hide fall below the screen (outer, on its side). | Not checked. | done, in 0.4.41-rc1. The layout map scrolls, with a sticky action row. The short view drops the extra instructions. |
| A-15 | In Files, Cut, Copy, Rename and Delete are clipped on narrow screens. | Not checked. | done, in 0.4.41-rc1. File actions stay together and the count moves to their end. Checked at 382 × 580, 385 × 571 and 594 × 368. |
| A-16 | At 382px the three-dot menu makes a second header row: 113px of header. | Not checked. Belongs to B-01. | see B-01. The compact bar keeps the pane menu on its one line. |
| A-17 | Workflow: long agent names overflow their box; large workflows clip lines. | Names: believable, the box is a fixed 170px and the name is not cut. Lines: the diagram scrolls sideways and is a list on a phone; a clipped line would be a bug, wants a picture. | covered by the existing name ellipsis and E-09 to E-12. Diagram scrolling and the phone list still need device checks. |
| A-18 | Station Check: a 495px table in a 365px dialog. | Not checked. Stack the rows where it is narrow. | done, released in 0.4.40: on a phone what was found goes under the name |
| A-19 | The Workflow button's words run past its pane in Watch. | Believable: the button says shape, lines and writer on one line. Cut it with an ellipsis; the full words are in the diagram. | released in 0.4.40, not checked in a browser: cut with an ellipsis |

### Logic and interaction

| Id | Finding (Codex) | Response (Claude) | Status |
|----|-----------------|-------------------|--------|
| A-07 | A saved 24px reading size becomes 15px on unfolding to landscape. | Consistent with the code: the phone's reading size is a phone-only setting, and "phone" is width under 760px. A symptom of the one cause above. | done, released in 0.4.40: a conversation's reading size is this device's on any touch screen. A terminal's stays the phone's alone |
| A-08 | A layout's buttons scroll out of sight with nothing to show there are more, and the scroll goes back on a refresh. | Fair, and it is my change in v0.4.39: the row slides, as the top bar does, but shows no fade at its edge and does not keep its place. Add both. | done, released in 0.4.40: the row fades where there is more and keeps its place when drawn again |
| A-09 | Unfolded, touch targets shrink: the role chip from 44px to 16px, folder controls 14px, three-dot buttons about 30×26px. | Consistent with the code: the 44px sizes are inside the phone's width rule. A symptom of the one cause above. The role chip is new in 0.4.38 and was never given a finger-sized form outside the phone rule. | done, released in 0.4.40: 44px targets in a conversation's bar and for three-dot buttons under (pointer: coarse) at any width |
| A-20 | Tab inside a dialog reaches controls behind it; a menu opened with Enter does not take the keyboard. | Confirmed in code: `dialog` and `showMenu` neither hold focus nor move it. A real accessibility gap on a computer. Small fix. | done, released in 0.4.40: Tab stays in the dialog on top; a menu takes the keys (arrows, Home, End, Escape, Tab) and gives them back; Escape with a menu open no longer also closes the dialog under it |
| A-21 | Performance explains its figures only on hover. | Believable. A tap should show the same words. | done, released in 0.4.40: a tap on a figure shows its words on a touch screen |

### Usability: room to read, type and use a terminal (second pass)

| Id | Finding (Codex) | Response (Claude) | Status |
|----|-----------------|-------------------|--------|
| B-01 | The Chat header can take 192px: back, name, role, station, agent, project, folder, next, context, menu, switch, unread. Proposes one line of 48 to 56px, with the rest shown on a tap of the name. | Agree with the direction, and it matches the owner's report of 17 Dec ("can't read the text on top"). Caution: several of those lines were asked for by the owner (the folder, the chips, the role chip), so what moves behind a tap is the owner's choice, item by item. My change in 0.4.39 made the narrow header readable by adding a line, which is the opposite of this; it should be replaced by the one-line header, not kept beside it. | done, in 0.4.41-rc1. One-line compact header with an explicit restore control. Details stay available in the expanded header. |
| B-02 | The composer takes 100 to 143px empty. Proposes one line, with attach, model and keys under a plus. | Agree for a phone and for narrow panes. Hold-to-talk and Send stay; model and keys go under the plus. | done, in 0.4.41-rc1. Compact mode keeps a short editor, Send, dictation and Keys where they fit. Model moves into the plus menu when hidden. |
| B-03 | A draft of four to eight lines pushes Send off the screen. | Not checked, but it follows from a box that grows without a limit. Certain fix: the box grows to a few lines and then scrolls inside; Send keeps its place. | done, released in 0.4.40: the box takes at most three tenths of the room in sight, then scrolls inside; Send keeps its place. Measured at six phone sizes (tests/insight.rs) |
| B-04 | When the keyboard is up, hide secondary bars, show a way to put the keyboard down, keep the draft and place on rotation. | Partly there already: with a keyboard up the deck hides the top bar and some rows. What is missing is the pane's own header shrinking and the composer's second row going. Do it with B-01 and B-02. "Do not open the keyboard on entering a conversation": I believe it does not, not checked. | done, released in 0.4.40: under 440px in sight the bar is one row (back, state, name, next, menu); under 260px with a keyboard up it steps aside. No button to put the keyboard down was added |
| B-05 | Return adds a line on the outer screen and sends when unfolded on its side. | Confirmed in code: Enter sends unless `isPhone()`, which is width. A symptom of the one cause; until that is fixed, this one line can ask about touch instead of width. An unfinished message sent by accident is the worst outcome on this list, so it goes first. | done, released in 0.4.40: Return starts a line on any screen used with a finger; Ctrl or Cmd with Enter sends anywhere |
| B-06 | The terminal has up to seven bars around it; typing straight into the terminal leaves 76px more than the command box. Proposes the terminal as the main thing, the command box optional. | Agree it is crowded. Disagree with dropping the command box by default on a phone: it is what makes dictation, paste and editing a line work with a finger, and it was built for that. Make it one tap to fold away and remember the choice per pane. Remove the doubled title and move Fitted and usage into the menu. | done, in 0.4.41-rc1. Keep the native touch editor available, with a remembered toggle per pane. The short view gives priority to terminal output. |
| B-07 | A phone on its side needs a compact arrangement of its own. | Agree. At 368 to 402px of height nothing else here helps enough. One bar at the top, one at the bottom, everything else behind the menu. | done, released in 0.4.40: the same one-row bar and, where the pane is 520px wide, the message box and its buttons in one row |
| B-08 | Typing a reason for an approval leaves 9px of it in sight; Allow and Deny are gone while the chat's composer stays. | Not checked; if right it is the most serious finding after B-05, since an approval is what the phone is for. While an approval is being answered, its card takes the composer's place. | done, released in 0.4.40: reason, Allow and Deny stay in sight; what is asked scrolls; the message box waits while a reason is typed in a tight room |
| B-09 | Making a desktop window shorter (1280×690 and under) hides the top bar as if a keyboard had opened. | Confirmed in code: a keyboard is "the window is under 78% of the tallest it has been at this width", with no question of whether anything is being typed in or whether the device has a touch keyboard. 690 is under 78% of 900. Small, certain fix. | done, released in 0.4.40: a window made shorter is a keyboard only on a touch screen with something being typed in |
| B-10 | On the unfolded phone, two cramped panes share the room above the keyboard. Proposes that the pane being typed in fills the layout while typing, and that panes too narrow to use become tabs. | Agree with both. The phone already shows a layout one pane at a time; the missing piece is doing the same on a wider touch screen when a keyboard is up, and a least width for a pane. | done, released in 0.4.40: on a touch screen wider than a phone the pane typed in has the layout while the keyboard is up; panes that would be under 300px are shown one at a time with a tab each. Touch only; a computer's layout is unchanged. Whether a real phone's keyboard stays up through the redraw is not known |
| B-11 | Opening the extra keys in Chat can push the message box and Send out of sight. | Not checked. Same family as B-03: the composer's parts need a fixed order of what gives way first. | done, released in 0.4.40: the box is capped (B-03), so the composer keeps its place; the test of a question with the keys open passes. The keys row was not measured at the review's sizes |
| B-12 | Role, station, project, folder and state are shown in several places at once. | Agree; settled by B-01. | see B-01. Swipe or tap to restore the details. |
| B-13 | Other screens: the fleet's sections, the 288px sidebar, the New session bar over the list, long forms, Settings as many dialogs. | Sidebar that folds away: agree, and it gives the most room on a small computer window. The rest are matters of taste without a measured problem; leave until one is reported. | partly done, in 0.4.41-rc1. Sidebar toggle and swipe, keyboard shortcut and a return control in the folded header. The broader settings redesign remains open. |

### New features proposed

| Id | Proposal (Codex) | Response (Claude) | Status |
|----|------------------|-------------------|--------|
| C-01 | Focus mode: one button hides navigation and secondary controls; Stop and alerts stay. | The most useful of the proposals and cheap once B-01 exists, since it is "the compact arrangement, by choice". | done, in 0.4.41-rc1 as two independent controls. Fold either bar or both. The keyboard temporarily hides secondary controls. |
| C-02 | Reading mode: bars fold away while scrolling back. | Reasonable on a phone. After B-01 and B-02, to see whether it is still needed. | manual swipe, in 0.4.41-rc1. Automatic movement during reading stays declined because it would move text under the finger. |
| C-03 | Three densities: comfortable, compact, focus. | Not yet. A setting with three values triples what has to be tested, and Appearance already has a size. Fix the defaults first. | declined for now |
| C-04 | A floating button to switch to the agent that needs you. | The header's "Next" already does this; it is one of the things B-01 must keep in the one line. No second control. | declined |
| C-05 | A bar of tabs at the bottom on a phone: Home, Sessions, new, Inbox, More. | A redesign of the phone's navigation, with no finding behind it. Not now. | declined for now |
| C-06 | Continue on another device where you left off; drafts shared. | The deck already opens on the last place per browser. Drafts kept on the station is a real feature and a separate piece of work. | partial, in 0.4.41-rc1. Same-tab text drafts survive reload and face changes. No automatic transfer of unsent messages or files to a different machine. |
| C-07 | Targets to hold future work to: a conversation gets at least 70% of the height (60% with a keyboard), headers 48 to 56px, 44px targets, Send and Allow/Deny always in sight. | Agree with having numbers, and these are sensible. They belong in `DECISIONS.md` once the owner agrees, with a browser test that measures them at the phone's sizes so they cannot slip. | partial. Use these as targets. Tests measure available space, reachability and scrolling. A 175 px landscape keyboard viewport cannot always fit every target at once. |
| C-08 | Pictures compared before each release at every screen size. | Agree in a smaller form: a test that measures (is Send in sight, is the menu inside the screen, how tall is the conversation) at five or six sizes. Measurements fail loudly; compared pictures fail on every pixel and get ignored. | expanded, in 0.4.41-rc1. Twelve viewport configurations, extra keys, simulated insets and selection through refresh, plus a mixed-layout Files test. |

### Reported by the owner

| Id | Report | Response (Claude) | Status |
|----|--------|-------------------|--------|
| D-01 | 17 Dec 2026: the Model sheet for a Codex pane lists no models, only "Other…" and a box to type a name in; Claude Code's lists six. | By the decision of 16 Nov 2026: Claude Code documents a fixed set of names, so those are the list; Codex's models change with the account and its catalogue "was not read on this machine". Codex does keep its catalogue in a file of its own on the station (`models_cache.json` in its folder: 13 models on the building machine with Codex 0.178.0, each with a name to show, a description and its levels of effort). The station could read that file and offer those, with the effort levels each one takes, falling back to "Other…" where the file is missing or not understood. It is a file of another program's with no promise about its form, so it is read as data and never trusted for more than names. | done, released in 0.4.40: Codex's own list is read on the station and offered. Not tried against a real Codex |
| D-02 | 17 Dec 2026: "why does it say there are 8 running tasks?" A Claude Code pane's Chat said so; nothing was running. | A fault of spandeck's. It reads what an agent left running from the agent's session file, and missed two ways a task ends there: a task that ends in the middle of a turn (written as an attachment, not as a message), and a task the agent stops itself (no notice at all, only the result of its stop). Each such task was counted for ever: eight commands and ten sub-agents in that pane, the oldest four days old. Both are read now. | released in 0.4.40; first installed on spark2 on 17 Dec 2026: this pane went from 24 listed as running (13 commands, 11 sub-agents) to 0 after the upgrade. Unit test with both shapes as a real session has them |
| D-03 | 17 Dec 2026, found by the gate: `phonescroll.rs`, `the_rest_of_a_terminals_history_on_a_phone`, fails on the building machine at its last step (a drag over a full-screen program that listens for the mouse sends no wheel turn; the wait for `^[[<65;` times out). | A fault released in 0.4.39, found by bisecting the deck's files: the rule for a narrow Chat header (commit c731b0d) was written as "every bar that is not the phone's conversation" and so also took the bar of a phone's pane shown as its terminal, which wrapped. With that, a finger's drag over a full-screen program on a phone no longer reached it in the test browser (the page got no touch events for it). Why a wrapped bar has that effect was not established; that the rule is the cause was: the test fails with it and passes without it. | done, released in 0.4.40: the rule is for a conversation that is a pane among others (`.chat-pane > .chat-bar`). The test passes 6 runs of 6. Not seen on a real phone, before or after |
| D-04 | 17 Dec 2026, seen by a sub-agent: `phase6.rs`, `project_memory_captures_activity_and_briefs_a_new_agent`, failed 1 run in 10 (edits came back as `[lexer, parser]`, not `[parser, lexer]`). | Read as a tie in the notes' order when two are written in the same millisecond (`ORDER BY ts DESC, id DESC` in `memory.rs`). Not run on the commit before, so "already there" is inferred. Not changed. | done, released in 0.4.40: an edit's row that moves in time is put after every other row not later than now (`db.rs`); the test passed 40 runs of 40 afterwards |
| D-05 | 17 Dec 2026, found by the gate: `filespanel.rs`, `names_and_previews_are_text_and_a_download_is_a_tickets_link`, failed about half its runs at the double tap on a picture (the picture stayed at its own size). | A slip in the deck, there since the picture's zoom was written: "no first tap yet" was kept as time 0 and compared with the clock alone, so any tap in a page's first 400 ms counted as a second one. A person cannot tap that soon; a test can. | done, released in 0.4.40: asked only when there was a first tap; 16 runs of 16 |
| D-06 | 17 Dec 2026, seen in the layout's own picture: in a pane about 190px tall, an approval's reason, Allow and Deny are below the edge of the cards above the message box; they are reached by scrolling those cards, or from Approvals in the top bar. | It was so before 0.4.40 (the old picture shows them half cut), and the role chip of 0.4.38 took another row from such a pane. Where a pane is too short for both, the approval should have the room and the message box wait, as it does while a reason is typed. | done, in 0.4.41-rc1. A short chat pane gives a pending approval the space usually reserved for composing. The draft is retained. |

### System and workflow findings (Source C: `docs/ux-recommendations.md`, Codex, 17 Dec 2026)

Numbers are that document's. Its Control Deck half repeats sources A and B and is answered
by the rows above. "Confirmed in code" is by reading only: none of these was run again.

| Id | Finding (Codex) | Response (Claude) | Status |
|----|-----------------|-------------------|--------|
| E-01 | Moving a folder into one that is there (or to another disk) can delete what was skipped: the source is removed although entries were skipped. | Confirmed in code (`files.rs`): the move removes the source when no *error* was added, and a skipped entry is not an error. What the walk skips: a link to a folder, a special file, a folder it cannot read, and anything deeper than its limit; the last two are real loss. A skipped nested file of the same name was not traced. Fix: a skip counts as "not all of it was copied", and the source is kept. | done, released in 0.4.40: a skip keeps the source; unit test of a merge with a link to a folder |
| E-02 | A layout save and a workflow save at once: both say saved, one is lost. | Confirmed in code: both read the whole project file, change their part and write it all back, with nothing held between; both also write the same temporary file. Rare with one owner (it needs two saves in the same moment), but what is lost can be the rule on who may write to whom, and the fix is small: one lock a project around read, change, write, for every writer of the file. Merging edits and reporting conflicts is more than is needed. | done, released in 0.4.40: one lock for every writer; a test of 40 saves of each at once, which failed without it (it also met a file that was empty: both wrote through one temporary file) |
| E-03 | A result refused for a finished task still overwrites its report. | Confirmed in code (`tasks.rs`): the report is written before the change of state is checked. Fix: check first, write after. | done, released in 0.4.40: asked first, report staged; station test |
| E-04 | Cut in a web pane removes the text although nothing reached the clipboard. | Confirmed in code (`browser.js`): the cut is sent after `copy()` whatever it answered, and `copy()` itself does not wait to hear that the clipboard took the text. Fix: cut only on a confirmed write. | done, released in 0.4.40: cut only after the clipboard took it; browser test with a clipboard that refuses and one that takes |
| E-05 | Two final pieces of one upload at once make `name` and `name (2)`. | Likely: the look for "already finished" is made before the upload's lock is taken, not inside it. Fix: look again inside the lock. | done, released in 0.4.40: asked again inside the lock; a test of the last piece sent four times at once, which made "(2)" without it |
| E-06 | A finished task can be finished again: new summary, second message. | Confirmed in code: a change to the same state is let through. Fix with E-03: one result a task; the same one again gets the first answer, a different one is refused. | done, released in 0.4.40: with E-03: another result is refused, the same one is answered and nothing is sent twice |
| E-07 | Pair, with a critic first and no builder, draws critic to critic and cannot be saved. | Confirmed in code (`preset` in `workflow.js`): the builder falls back to the first name, which can be the critic. Fix: choose the critic first, then a builder that is not it. | done, released in 0.4.40: critic first, then a builder that is not it; browser test, saved |
| E-08 | The dialog says the agents are told the check; they are told one exists. | Half agreed. The dialog already says which things the station holds agents to and which it does not. Only "the command" is wrong: the agents are told there is one and to ask the owner. Change the sentence. | done, released in 0.4.40: the sentence under the limits rewritten |
| E-09 | With ten agents, lines bend out of the top of the drawing, by up to 95px. | Mine, from 0.4.39: a line bends up to 250px to one side to go round a box, and the drawing has 14px above its top row. The test looked at four agents. Fix: the drawing is sized from where the lines go, and the test gets a ten-agent case. | done, released in 0.4.40: the drawing is sized from its lines; browser test with ten agents |
| E-10 | Pressing a box after scrolling sideways puts the diagram back at its start. | Confirmed in code: every change builds the scrolling box anew. Keep its place across a redraw. Same fault as A-08. | done, released in 0.4.40: scroll and keys kept across a redraw; browser test |
| E-11 | Enter on a role chip arms its box instead of opening the roles. | Confirmed in code: the chip stops a press from reaching the box, but not a key. | done, released in 0.4.40: a key on the role is the role's; browser test with real keys |
| E-12 | At 375px, a long name pushes "Add a line" out of its row. | Believable: the row wraps, but a chooser is as wide as its longest name. Give choosers a greatest width. | done, released in 0.4.40: a chooser is never wider than its row; browser test at 375px |
| E-13 | A refused save shows its error twice. | Confirmed in code: the call shows it and the Save button shows it again. | done, released in 0.4.40: one error; browser test |

### Product ideas (Source C)

| Id | Proposal (Codex) | Response (Claude) | Status |
|----|------------------|-------------------|--------|
| F-01 | Live workflow: messages along the lines, who has the work, verdicts, rounds. | Agree. Already in the workflow's design as unbuilt: the status strip and lit lines. | done, released in 0.4.40: a read-only strip over the diagram and Watch (who has the work, the round, the last verdict, a stopped line), lit lines on the diagram |
| F-02 | Mission Control: one view of the fleet's work, requests, stalls and cost. | Mostly what the fleet's home, Needs you and Watch already are. Improve those; no fourth overview. Cost is only known where an agent reports it. | declined as a new page |
| F-03 | Hand over: move work to another agent, model or station with its context. | Agree it is worth having. `delegate`, tasks and recall are the parts; an owner's button that joins them is missing. After the workflow is enforced. | partial, in 0.4.41-rc1. Hand over opens a reviewable note addressed to another running agent. It does not reassign the task or transfer working files. |
| F-04 | Checkpoints before large changes, with a diff and restore. | Not now. Git and worktrees are the checkpoint, and the agents keep their own. A second system of snapshots is a lot to get right for files that are not spandeck's. | declined for now |
| F-05 | Loop detection, with Pause, Redirect, Replace. | In the plain form: the station counts review rounds and minutes and stops at the limit (in the design, unbuilt). Guessing "this looks like a loop" from output would cry wolf. | done, released in 0.4.40: along a review line the station counts rounds and times the wait for each answer, and at the limit refuses the next hand-over and tells the owner. By the owner's word of 17 Dec 2026 ("complete the fixes with the recommendations") the count is a job's: it starts again with the owner's message to the reviewed agent or a task from an agent that is not its reviewer, and the owner alone can allow 1 to 20 more rounds (`workflow.allow`). Not counted as a new job: what the owner types straight into the agent's pane. No guessing of loops |
| F-06 | Budgets: cost, tokens, time, rounds. | Rounds and minutes: as F-05. Tokens where the agent reports them. Cost in money is not known for subscription sign-ins, so no promise there. | done in part, released in 0.4.40: rounds and minutes, as F-05. Tokens and money: not built |
| F-07 | A timeline of everything across stations, with a slider. | The record exists on each station. A list by time, yes, low priority; the slider, no. | partial, in 0.4.41-rc1. The Inbox activity list merges recent events by time across reachable stations. It is bounded and has no slider. |
| F-08 | Workflow templates. | Four shapes exist. Saving one's own is small; after E-07. | done, in 0.4.41-rc1. Named local templates map by agent position. Project check commands are excluded. |
| F-09 | A morning briefing. | As a list of what happened since the deck was last open, yes. A written summary needs a model's turn and somebody's account to pay for it: the owner's choice. | done, in 0.4.41-rc1 as a deterministic list in Inbox. Counts logged work ending, tasks, approvals, failures and limits. No model call or inferred costs. |
| F-10 | Check Spandeck, with a scrubbed export. | The check exists (Station check, `spandeck doctor`). The export a person can read before sharing is a good addition for issues on a public repository. | done, released in 0.4.40: `spandeck doctor --export` and "Text to share…" in Station check; an allow-list of fixed words, numbers, versions and path shapes; the owner's alone |

### Duo and microphone follow-up (0.4.41-rc2, issue #3)

These results supersede the RC1 handling of B-01, B-02, B-06, B-13, C-01,
C-02 and C-08 for single touch panes. Native device checks remain open.

| ID | Report | RC2 behavior | Verification |
|---|---|---|---|
| U-10 | Header and sidebar take too much room. | Tap the name or swipe down for details. Swipe up on the sheet title to close it. The sidebar floats unless pinned and can be resized when pinned. | Check drawer width, details, draft and restoration. |
| U-11 | Little room for messages and terminal output above the keyboard. | Hide the message box under **+** and tap **Write** to return. Terminal starts with one line and a **Keys** button. | Measure both content areas with insets, check Send and count terminal rows. |
| U-12 | A taller fitted terminal lost access to earlier history. | Include live rows when offering **Earlier output** after a reload. | Reopen a long build log and load earlier lines. |
| U-13 | A hold, another tap or delayed permission could leave dictation unresponsive. | Earlier hold threshold, immediate restart after a hold, timer, cancellation, explicit silence feedback and selection replacement. | Browser event tests cover empty results, typing, cancellation and retry. |
| U-14 | Interrupted or failed station recordings could lose the clip. | Recover available audio, show level when available, wait for a busy station and offer a one-minute in-memory retry on the same station. | Test interruption, a failing transcription command, retry and no automatic message submission. |

With a one-line draft and simulated keyboard, Chromium measured the
following CSS pixels. The screen heights include the keyboard. Usable
height excludes the keyboard and any top inset. Each case also has a
34 px bottom inset when the keyboard is down. These measurements use a
completed reply and an empty terminal editor. RC1's figures below use
different content.

| Window | Cutout | Usable height | Chat log | Terminal output |
|---|---|---:|---:|---:|
| 466 × 678 | 84 right | 306 | 206 | 256 |
| 669 × 951 | 82 top | 435 | 335 | 385 |
| 951 × 669 | 84 right | 323 | 223 | 227 |

On Linux ARM64, 543 workspace tests, 32 focused browser and station
checks and five live canary checks passed. In Chromium with synthetic
microphone input and a test transcription command, ten taps in each
editor and four short holds in each editor returned text. Immediate
restart worked after each hold. A separate one-minute recording released
the stream and left no recording on the test station. These checks do
not measure speech accuracy or native Safari behavior.

### Follow-up after 0.4.40 (0.4.41-rc1, issue #3)

| Id | Finding | What changed | Check or limit |
|----|---------|--------------|----------------|
| U-01 | A long draft and extra keys could hide Send even after B-11. | Reserve room for the editor tools, cap growth by pane height and scroll the key row. | Rechecked with eight lines and simulated keyboards. |
| U-02 | The last reply moved off screen after dismissing the keyboard. | Remember the reading position before the browser changes the bars. | The Chat browser test checks the last reply and a position farther up. |
| U-03 | Highlighting a reply and waiting for a refresh could lose the selection. | Preserve native ranges and use the selection captured when opening the terminal menu. | Tested with simulated Mac edit commands and Control shortcuts. Real Safari is outstanding. |
| U-04 | Remote Cut could delete a different selection after a delay. | Keep a single-use ticket and verify the editable range after the clipboard accepts the text. A quick Paste waits for the pending copy. | Tested changed selection, refusal and successful cut. |
| U-05 | An acknowledgment could erase the next draft. | Keep edits made during Send and retain text per pane in session storage. | No transfer of pending attachments on reload. |
| R1 | A merge move could lose new or modified entries. | Compare source inventory, metadata and contents with the copy. Remove only checked names and empty directories. | Concurrent editing during the final unlink remains possible. |
| R2 | New project replaced damaged settings. | Only create a missing file. Publish without overwriting a competing file. | Invalid TOML and wrong types leave the original in place. |
| R3 | Racing results produced several messages or accepted a different report. | Serialize publication, compare the complete result and condition the task transition on the original state. | Concurrent submissions and changed retries tested. |
| R4 | A failed report rename could leave a completed task. | Publish first, surface failures and allow an identical retry to repair a missing report. | A failed database update can leave an unreferenced file. |
| U-06 | Local developer trees lost symbolic links and merges overwrote nested names. | The deck preserves local links on capable Unix stations. Merge and skip protects existing entries. | No cross-station link recreation or full conflict preview. |
| U-07 | Concurrent workflow edits, duplicate review lines and late starts. | Compare the loaded workflow on save, validate review pairs and limits, include rules in the start digest. | Writer remains advisory. Checks stay private and are never executed automatically. |
| U-08 | Agent and review tools. | Antigravity last-session discovery, Diff on Watch and approval cards, a fresh effort indicator on model restart. | Antigravity index tested with a fixture. Live account testing remains open. |
| U-09 | State folder growth was invisible. | Performance → Storage reports sizes and changes on demand. | Bounded scan, no automatic pruning. |

**Verification on 18 Dec 2026.** On Linux, 543 workspace checks passed,
plus the 54-test browser run and the five checks in the live canary script
(Claude Code, Tailscale and two linked stations). Native input and device
acceptance on a Mac, iPhone and folding phone are still outstanding. See
[the device checklist](docs/beta-checklist.md).

The following CSS pixel measurements use a simulated keyboard, one
conversation with activity showing and a separate shell with a two-line
command. The visible viewport includes the simulated top inset. The target
of 60% for conversation content remains a goal on the busiest screens.

| Simulated window | Visible height | Chat log | Terminal output |
| --- | ---: | ---: | ---: |
| 669 × 951 with 82 px top inset | 517 | 303 | 311 |
| 951 × 669 with 84 px right inset | 323 | 190 | 196 |
| 382 × 580 | 302 | 170 | 178 |
| 594 × 368 | 175 | 122 | 125 |
| 402 × 874 with 59 px top inset | 430 | 239 | 247 |


The original priorities below describe the 0.4.39 audit.

## Original order of work

0. **Before the next release, the four that can lose something:** E-01, E-02, E-03 with E-06,
   E-04. Each is a few lines and a test of the case that was found.
1. **Certain, small, and each one a bug:** B-05 (Return), B-09 (a short window is not a
   keyboard), A-01 with A-02 (menus scroll and keep clear of the edges), B-03 with B-11 (Send
   keeps its place), B-08 (Allow and Deny in sight), A-20 (focus in dialogs and menus), A-08
   (the layout's row shows there is more).
2. **The one cause:** touch and room as two questions instead of width alone. This closes
   A-07 and A-09 and makes the rest fit a folding phone. It wants a short plan first.
3. **The header and the composer** (B-01, B-02, B-04, B-07), once the owner has said what
   may go behind a tap. Then C-01 comes nearly free.
4. **Panes that are too narrow** (B-10, A-04, A-10, A-11).
5. **Measured, not pictured** (C-08, with C-07's numbers), so none of this comes back.

## What I would not take from the review as it stands

- Its numbers are from simulated screens and a simulated keyboard, as it says itself. The
  directions are right; the exact pixel counts should not be quoted as measured on a
  device.
- "Apple Duo" and "iPhone 18" sizes are the reviewer's assumptions about those screens.
- Where it says to move something out of sight, check `DECISIONS.md` first: several of the
  lines it counts as clutter were put there on the owner's request.

## Remaining device checks

- Every "not checked" row above, on the device it was reported for.
- Verify the real keyboard, safe areas and installed Home Screen viewport in every fold position. Confirm all hidden controls can be restored.
