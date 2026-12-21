# spandeck

An always-running daemon (`spandeckd`) and a web Control Deck for running AI coding
agents (Claude Code, Codex, OpenCode, Antigravity) in panes across your own machines.

![A project layout in the Control Deck: a shell and two agents side by side, one of them asking before it runs a command](docs/images/layout.png)

*The layout, Fleet, Watch and phone terminal screenshots show the 0.4.40 interface. See [the changes in 0.4.41](#whats-new-in-0441) for the new touch controls.*

- **Stations**: every machine under your Tailscale login that runs spandeckd. They find
  each other by themselves; you approve each one into your fleet once. A machine that
  cannot have Tailscale is reached over your own `ssh` instead.
- **Crew**: agents in panes. Hooks report what each one is doing: working, needs you,
  done, error. Agents write to each other and hand each other tasks.
- **Control Deck**: the web app every station serves, the same from any of them. Zoom
  from fleet to station to pane. Mouse first: click to focus, drag to resize,
  right-click for everything. It works on a phone.
- **Ship's log**: every state change, tool call (name and result, not contents), message
  and block, in SQLite on the station that saw it.

```mermaid
flowchart LR
    B["Your browser<br/>or phone"] -- "Control Deck: any station<br/>shows the whole fleet" --> S1
    subgraph fleet["Your fleet"]
        S1["Station (spandeckd)<br/>panes: Claude Code, Codex,<br/>OpenCode, Antigravity, shells"]
        S2["Station (spandeckd)<br/>its own panes"]
        S3["Linked station (spandeckd)<br/>its own panes"]
        S1 <-- "Tailscale,<br/>signed calls" --> S2
        S1 <-- "your own ssh, where<br/>there is no Tailscale" --> S3
    end
    S2 -. "optional: agents use keys<br/>they never see" .-> V["AgentVault"]
```

One daemon per machine keeps the panes alive: a browser that closes, a network that
drops or an upgrade of spandeck itself ends nothing. Whichever station you open shows
every station, and passes what you do on to the one it is for.

**Contents:** [Install](#install) · [Quick start](#quick-start) ·
[The Control Deck](#the-control-deck) · [A builder and a critic](#a-builder-and-a-critic) ·
[Layouts](#layouts) · [Looking after stations](#looking-after-stations) ·
[Agent programs](#agent-programs) · [Adding a machine](#adding-a-machine) ·
[Without Tailscale](#without-tailscale) · [Local models](#local-models) ·
[Usage and cost](#usage-and-cost) · [From your phone](#from-your-phone) ·
[What it does](#what-it-does) · [Not verified](#not-verified) · [More documents](#more-documents)

Read [the project decisions](DECISIONS.md), the [0.4.41 supplement](docs/0.4.41/DECISIONS.md), the [0.4.42 supplement](docs/0.4.42/DECISIONS.md), the [0.4.43 supplement](docs/0.4.43/DECISIONS.md), the [0.4.44 supplement](docs/0.4.44/DECISIONS.md), the [0.4.45 supplement](docs/0.4.45/DECISIONS.md) and the [0.4.46 supplement](docs/0.4.46/DECISIONS.md) before changing anything. These decisions take precedence over other documents.

## Status

**0.4.47** is the stable release. Run `spandeck update` on the station
serving the Control Deck and the station running the agent, then reload
the deck. To roll back, run `spandeck update v0.4.46`.

Spandeck is built on one Linux arm64 machine and tested there and in CI on
macOS, Linux and Windows, and is in daily use on a fleet of Linux machines, Macs and one
Windows 11 PC, mostly from a phone. Windows is new since 0.3.0 and its programs are not
code-signed yet: where Smart App Control is on, Windows blocks them. It is young: see
"Not verified" below before you rely on it.

## Requirements

- macOS (Apple silicon or Intel), Linux (x86-64 or arm64, glibc 2.35 or newer) or
  Windows (x64, Windows 10 1809 or later).
- [Tailscale](https://tailscale.com), signed in, on every machine you want as a station.
  spandeck uses it to find your other stations and to know who is connecting. A machine
  that cannot have it can still be a station: see [Without Tailscale](#without-tailscale).
- `git`, and at least one agent CLI installed and signed in: Claude Code, Codex, OpenCode
  or Antigravity. spandeck can install them for you (see [Agent programs](#agent-programs)).

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/michaelbaker-dev/spandeck/main/scripts/install.sh | sh
```

Windows (x64, Windows 10 1809 or later; in PowerShell, no administrator needed). Windows
support is new: read "Windows" in `DECISIONS.md` for what differs. A Windows station runs
while you are logged on. spandeck's programs are not signed, so a machine with Smart App
Control on refuses to run them (and builds made from source there too): it has to be off.

```powershell
irm https://raw.githubusercontent.com/michaelbaker-dev/spandeck/main/scripts/install.ps1 | iex
```

This downloads the release for your machine from
[Releases](https://github.com/michaelbaker-dev/spandeck/releases), checks its SHA-256,
and puts `spandeck` and the short command `sd` in `~/.local/bin`. To do it by hand,
download the `.tar.gz` for your machine and its `.sha256`, check it, and copy the two
binaries onto your `PATH`. Each release file also carries a GitHub build attestation:
`gh attestation verify <file> --repo michaelbaker-dev/spandeck`.

[Release preparation](docs/release/DECISIONS.md) runs alongside CI on upcoming
versions. A version tag selects packages from the same commit and verifies
all five downloads and their checksums before publishing.

Or build from source with a current Rust toolchain: `cargo build --release`.

## Quick start

```sh
spandeck service --install     # start spandeckd at login (or run `spandeck daemon` in a terminal)
spandeck doctor                # check the station
spandeck cc                    # print the Control Deck address
spandeck project new --pane dev:claude:author   # in a repo
```

From another device on your tailnet, open `http://<station>:7391/`. The first time, the
page shows a code and asks you to approve the browser: run `spandeck approve <code>` on
the station, or approve it under **Access** in a Control Deck that is already signed in.
On the station itself, use the address `spandeck cc` prints (it carries a local token).

To add a second station, use **Add a machine** in the Control Deck (below), or install
spandeck on it and run `spandeck fleet --join <first station>` (if it already has
fleet-mates, they all come with it: there is only ever one fleet), then approve the code on
the first station, or on any station already in its fleet. Stations under your Tailscale
login see each other without this, but neither controls the other until you approve.

No two stations of a fleet have one name, capitals aside. A station takes its machine's
name unless its `config.toml` says `station = "..."`; when that name is already a
station's, its request says so and you give it another as you approve (the box on its
card, or `spandeck approve <code> --as <name>`), or it names itself as it asks:
`spandeck fleet --join <station> --as <name>`.

To update a station without losing its terminals: install the new release, then
`spandeck upgrade ~/.local/bin/spandeck`. If the new version does not start properly,
the station goes back to the one it was running and keeps every terminal.

## The Control Deck

### What's new in 0.4.47

- Chat accepts videos and other files up to **2 GiB each**. Pick a video
  with **+** and watch the upload progress and speed. Cancel with **×**
  or retry a failed transfer. When you press **Send**, the agent gets
  the file's path on its own station.

### What's new in 0.4.46

- A stale station name could open the wrong machine when you selected
  a pane. Spandeck now repairs conflicting rename records automatically.
- On a first Codex install, Spandeck starts the conversation with the
  approval mode and MCP settings you chose in Agent setup.

### What's new in 0.4.45

- Spandeck now finds models served only on a station's Tailscale address.
  It reads image support and context size from oMLX. [Automatic discovery](docs/shared-models.md)
  checks once a minute.
- In OpenCode Chat, tap **Model** or send `/model` or `/models` to search
  the full station list. Chat distinguishes the saved provider from the
  default for new panes. To replace a missing provider, confirm the model
  and any variant in Terminal, then send a message in the same conversation.

### What's new in 0.4.44

Chat leaves Codex’s internal memory footer out of replies. When Codex
shows **Back to bottom**, return to the latest line in **Terminal** and
send the saved draft again. Spandeck keeps your draft because Enter can
take you back to the latest line without sending it. The history shortcuts
no longer trigger a question. Reopening a real prompt shows its contents
and keys again.

### What's new in 0.4.43

- [Save OpenCode models](docs/shared-models.md) once for the fleet. Each
  synced station keeps its own copy. Importing a catalog preserves newer
  settings on other stations. An upgraded station can recover missing
  models even when its other settings are up to date.
- Check availability in **Agent setup** or with `spandeck models`. Check
  image input with **Test vision**. A missing selection stops launch
  before OpenCode can choose a different provider.
- Keep your reading position on a phone when a terminal clears its history
  and redraws it in batches.

### What's new in 0.4.42

Choose where to sign in from Chat or Terminal. On supported stations, a
private browser lets Claude Code or Codex receive the provider’s response
directly. Antigravity uses your device browser and the manual flow.
You can remember which option comes first for each agent type and station.

On Windows, new pair projects now fill in the optional user stage in
`PROCESS.md` even if Git checked out the template with Windows line endings.

GitHub Actions now prepares the five platform packages during CI. A tag
can reuse verified packages for that exact commit. See the
[release checklist](docs/release/DECISIONS.md).

### What's new in 0.4.41

- On touch screens through 1024 CSS pixels wide, a single Chat or Terminal
  pane uses one header. Tap the name for details or swipe down on the bar.
  Above phone width, **☰** opens the sidebar over the session. Pin it to
  keep it open and adjust its width. Swipe left to close it.
- **+ → Hide message box to read** gives Chat more space until you tap
  **Write**. Terminal starts with one command line. Tap **Keys** for
  shortcuts. A taller terminal can still fetch earlier output after a reload.
- The microphone shows elapsed time and a cancel button. A failed station
  recording can be retried for one minute. See [From your phone](#from-your-phone).

### More changes in 0.4.41

- On larger screens use the chevron to hide or show header details. On touch screens,
  swipe up or down on the header. Swipe the sidebar left to close it and use
  **☰** to bring it back. **⌘B** or **Ctrl+B** toggles the sidebar outside
  text fields and terminals. The browser remembers these choices.
- **Inbox → Since you were away** shows recent work, task changes, failures,
  approvals and workflow limits by station. The first look covers 24 hours.
  Later looks start at the previous successful read on this browser. The
  newest 500 log records per reachable station are checked. Opening it
  leaves messages unread. **Performance → Storage** measures the state folder
  on demand, with a change since the previous complete measurement.
- Use **Diff** on a Chat approval or in Watch to see tracked changes and
  untracked names. **Hand over…** in the pane menu opens an editable note
  for another running agent. Check the recipient and the text before sending.
  This leaves the original process, repository and task assignment in place.
- In Workflow, **Save template…** keeps a reusable diagram on this device.
  It assigns agents by their position and leaves the project's check command
  alone. Review the names before saving. If another window changed the
  workflow, reopen the editor to see the new version.
- **Continue the last conversation** now includes Antigravity. The station
  looks for a top-level transcript in that folder and skips sessions already
  in use. Test this on your installed agent version before relying on it.
- In Files on one Unix station, the updated deck preserves symbolic links,
  including relative and broken links. **Merge folders, skip existing files**
  copies missing entries. A move with skipped entries keeps its source. A
  relative link can resolve differently in its new folder. Transfers between
  stations keep their existing rules.


Every station serves the same deck. The bar at the top is the same on every screen (on a
narrow one it slides sideways):

| In the bar | What it is |
| --- | --- |
| **Approvals** | Permission questions from agents, on any station, with Allow and Deny. |
| **Inbox** | What needs you and what was said to you: messages from agents, notices from stations. |
| **Access** | Stations and browsers that asked to be let in, and the browsers signed in to the fleet. Approve, refuse, sign out. The same list on every station. |
| **Usage** | Tokens and estimated cost per model, project and pane ([Usage and cost](#usage-and-cost)). |
| **Performance** | A sentence per station, timings, restarts, clocks that differ, Tailscale key expiry. |
| **Agent setup** | MCP servers, skills, default model and effort, set once for every station. |
| **Tools** | Tools for agents (a browser, an MCP server of your own): installed by each station they are chosen for, pinned to a version, rolled out one station first or to the fleet. Also `spandeck tools`; the calls are in [docs/tools-api.md](docs/tools-api.md). |
| **Roles** | The role library: what a builder, a critic, a user or a short-visit reviewer (architect, performance, accessibility, security) is asked to be. View and change each prompt; a pane started with a role is sent it once, and one that is running is given a role from the chip that says its role (on its header, and on its row in Watch): it is sent the new role and the project's other agents are told. Also `spandeck roles`; [docs/roles-api.md](docs/roles-api.md). |
| **Appearance** | Themes for the whole deck, a layout or one pane: colours, fonts, borders. Seven are built in; your own are kept on every station. |
| **Stop all** | Stops every running agent turn on the fleet, and says for each station whether it was requested, confirmed or unreachable. |

![The fleet screen: a tile for each station with what its agents are doing, and Add a machine](docs/images/fleet.png)

The list on the left is the fleet: stations, their projects, and each project's layouts
and panes. A station has a colour, can be pinned to the top, and quiet ones can be folded
away. Right-click anything for what can be done with it.

**Files.** A station's files have a panel of their own (a station's or a pane's menu, or
a Files pane in a layout): browse, preview, create, rename, upload and download, drag
from and to the desktop, and copy between stations. Delete goes to a trash kept for seven
days, and nothing a running pane or project is using is deleted. Only you can use it: no
agent has a file method.

**Watch.** Each project has a Watch: a row per agent that says what it is doing, and
everything the agents and you say to each other as one thread.

![Watch: three agents of a project, one working, one that needs you, one done](docs/images/watch.png)

**Chat or Terminal.** Every agent pane has two faces: its terminal, and its conversation
as text with tool calls folded and approvals as cards. Copy and paste work as in any
other program, on a phone too. Where the browser does not let a page read the clipboard (a deck
opened over plain http, say), **Paste** shows a box: paste into it with the device's own
Paste or Ctrl-V and the text goes to the pane at once. That is also how a sign-in code
gets into an agent's terminal.

**Signing in to an agent (0.4.42).** Start sign-in in Claude Code,
Codex or Antigravity. Tap a recognized sign-in link or **Open sign-in…**
in Terminal. Chat shows **Sign in…** when a browser request arrives.
The chooser always waits for your choice. **Remember my preference** puts
that choice first for this agent type and station on this device.

- **On station** opens a temporary private window on the machine running
  Claude Code or Codex. Approve there. When the browser reaches the
  program’s local return address, the deck takes you back to the agent.
  Check the result there. **Back to agent** also closes the browser.
  The window expires after ten minutes.
- **On this device** opens a tab on the device in your hand. Use this for
  Antigravity and Google sign-in. If the provider gives you a code, paste
  it into the agent’s prompt. A link returning to `localhost` only works
  from a browser on the agent’s own machine.
- **Finish manually** keeps the original terminal prompts available.
  For a remote Codex session you can also run `codex login --device-auth`
  in a shell on that station. For Antigravity use `agy login --no-browser`.

The station option needs an updated deck and agent station, a working
station browser on Linux or macOS, and a new Claude Code or Codex pane
that requests a browser through `BROWSER`. Restart a pre-update pane
when convenient. Spandeck respects a custom `BROWSER`. A printed link
alone might only support the device or manual option.

**A web browser in a pane.** **+ Pane → Web browser** (or **Add pane** in a layout) opens a browser that runs on the
station and is shown in the deck: a pane like any other, alone or in a layout, on a
phone too. So a page only that station can reach (a dev server on `localhost`, a site on
its network) is in front of you wherever you are. It has an address box (an address, or
words to search for), Back, Forward and Reload; you click, scroll, type and paste in it;
**Copy** takes what is selected in the page, and pastes into a terminal pane as from
anywhere else. A page that asks for a file takes one from the device you are at; what a
page saves is kept in the station's `Downloads`, with **Save to this device** beside it.
Regular browser panes on a station share saved sign-ins. The temporary agent sign-in window uses a separate, disposable profile.

- **Which browser** is a station's setting: its menu, **Web browser…**. It lists the
  browsers the machine has installed (Chrome, Chromium, Edge, Brave), and Automatic
  takes the first of them. Where there is none, the dialog and the pane both offer
  **Download**: the station fetches Chrome for Testing, from Google, about 200 MB,
  into spandeck's own folder, and nothing else on the machine is changed. Only Chrome
  and browsers made from it can be shown in a pane; Safari and Firefox give another
  program no way to do it. A browser a tool fetched for itself (Playwright's) is not
  used.
- It is yours alone: no agent can look at a browser pane or use one, and the pane's
  terminal text says nothing of the page.
- It is pictures of the page, which is right for reading and typing: a film plays at
  the rate pictures arrive, and in silence. Not on a Windows station yet.
- **Sound** is a button in the pane's bar (a loudspeaker), shown where the station's
  browser can send it. Turned on, the pane is the page as one stream of picture and
  sound, thirty pictures a second, straight from the station's browser to yours;
  turned off, it is pictures again. The stream needs your device and the station to
  reach each other directly, which machines on one Tailscale network do. Through an
  SSH link they do not, and the pane says so and stays as it was. With sound on, the
  picture is about a sixth of a second behind (it is held back so that it and the
  sound arrive together), and on a screen with very small dots it is a little less
  sharp. A phone or an iPad plays sound only after a tap, which the button is.
- **The safety barrier (sandbox)** keeps a harmful page inside the browser. Ubuntu
  24.04 and some other Linux systems allow it only to a browser an administrator has
  set up, the downloaded one included. The pane then says so, does not start the
  browser, and gives both ways on: **Run it without its sandbox** (kept for that
  station; fine for pages you trust), or one command for an administrator to run once
  on the station, after which the barrier works. The same is in the station's **Web
  browser…** dialog, where the choice can be taken back.

## A builder and a critic

`spandeck project new` can set a project up by a recipe. There is one, `pair`: two agents
in one folder, a builder that writes and a critic that reviews, working through stages
that each end with the critic's written verdict.

```sh
spandeck project new --recipe pair --path ~/code/shop --brief brief.md
spandeck project new --recipe pair --builder codex --critic claude --brief "A page that tells the time."
spandeck project recipes      # what recipes there are
```

`--builder` and `--critic` name agent programs (default: claude and codex; they may be the
same). `--brief` is a file or the words themselves. `--name`, `--path` and `--no-open` are
as for any project. The recipe:

- makes the folder if it is not there, and a git repository if it is not one. A
  repository with no commit gets its first: the files written here and no others. If no
  author is configured the commit is by `spandeck <spandeck@localhost>`; your git
  settings are not changed.
- writes `PROCESS.md` (how the two work: who edits what, the stages from 0, Tools, to
  sign-off, what a finding needs, what is recorded) and `BRIEF.md` (what to build). A
  file of either name that is already there is yours and is kept as it is.
- defines two panes, `builder` and `critic`, both in the project's folder, and starts them.
- sends each its role as a message from you, once. Running the recipe again, or opening
  the project again, does not send it twice.

Without `--brief`, `BRIEF.md` asks you to write one, and nobody is told to start. Write
it, then run `spandeck project open <name>`: the roles are sent then.

The recipe answers no question an agent program asks: a pane that waits for you to trust
the folder, or to review hooks, waits as any pane does, and reads its role afterwards.
`PROCESS.md` is the agents' agreement, not something spandeck enforces: both work in the
same tree, and the critic keeps to `reviews/` because the file says so. Edit the file to
change how they work. Its text is `crates/core/src/recipes/pair-process.md`.

## Layouts

A project can have named layouts: which of its panes are on screen and how they are
arranged. They are saved in the project file, so they are the same on every device.

- **New layout:** the `＋` beside the tabs, then "New layout in <project>". It starts
  with the project's running panes.
- **Resize:** drag the line between two panes, at any time.
- **Move panes:** press **Arrange**, then drag a pane onto another. Dropping on an edge
  puts it on that side; dropping in the middle swaps the two. Drag panes in from the
  list on the left, or pick a shape (side by side, two over one, one + stack, grid).
- **Hide a pane:** the `▁` button on its title bar, or **Hide** in its menu. The other
  panes take its room, and it stays as a chip beside the layout's name, showing its
  state (amber when it needs you). Click the chip to put it back where it was, at the
  size it had. It keeps running while hidden. **Show only this** hides all the others;
  **Show all** brings them back. What is hidden is saved with the layout.
- A pane in a layout that is not running shows a button to start the project's panes.
- **Add pane** asks first what kind of pane: an agent, a shell or a web browser, which
  run a program, or **Files** or **Watch**, which show something and run nothing. A Files pane is the
  file browser at a folder of a station (the project's folder unless you say another):
  everything the Files panel does works in it, and the two share one clipboard. It
  opens at the same folder on every device; where you browse to in it is kept by the
  browser, and "Open here from now on" in its menu changes where it opens. A Watch pane
  is the project's Watch in a cell; a tap on an agent there goes to its pane in the
  layout. Both are saved with the layout, are hidden, moved and taken out like any
  pane, and taking one out deletes and stops nothing. On a phone each is a step of the
  layout, full screen.
- A station on spandeck 0.4.19 or earlier shows a Files or Watch pane as "This pane was
  closed" and keeps it; if a layout is saved there, the pane goes back to its default
  folder or project. Update the station to see it.

**What kind a pane is** is a word at the end of its row in the list on the left, and
in its header: `Chat` or `Term` for an agent, by how it is shown; `Term` for a shell;
`Files` and `Watch` for the two above, listed under their layout. The dot beside it is
the pane's state and nothing else; "What the dots mean", at the foot of the list, is
the key.

Workspaces, the other kind of tab, are kept in the browser only and can hold any pane.

**Workflow.** A project's **Workflow** button, on its layouts and over its Watch, opens a
diagram: a box for each of the project's agents and one for you, and a line for who hands
work to whom. The boxes stand as the layout's panes do, from the left. Start from a shape (builder and reviewer; plan, build, review; lead and
workers; free), drag from a box to another to join them (or press one, then the other),
press a line to make it one-way, two-way or a review, and press a box's role to give that
agent another. Under the picture the same lines are a list, which is all of it on a phone.
Saved, it is kept in the project's file and each agent is told in a note what holds for
it. The station then delivers an agent's message to another agent of the project only
along a line; anyone may always write to you, and what you send is never held back.

Along a review line the station also **counts the review rounds and times each one**. A
round is work handed for review and the answer to it; the station does not read what is
written, so a reviewer's question ends a round like any answer. Once the rounds you set
have their answers, or a round has waited longer than its minutes, the station hands
nothing more on for review along that line (the answer to work already handed over is
still delivered), and you get a notice. The rounds are a job's: the count starts again
when you write to the agent whose work is reviewed, when an agent that is not one of its
reviewers gives it a task (a lead handing out work), and when you save a change to the
workflow. Where a line is stopped you can also **allow it more rounds** (Allow 1 more
round, or More…, where the workflow is shown), without changing the workflow. Neither
agent on a review line can start its count again or allow itself more, and the count is
the station's, kept through a restart. A job you give by typing into the agent's own pane
is not seen as a new one: allow more rounds, or send the job as a message. The writer and
the check command are kept and told to the agents, and not held to; the check is never
run.

While agents work, a **strip over the diagram and over Watch** says what the station has
seen: who was last handed work and by whom, the round ("Round 2 of 3"), who is to answer
and for how many of its minutes, the last verdict, and a line that is stopped at its
limit. On the diagram the line last used is lit, the agent that has the work is marked,
and a stopped line is red. It is read only but for the two buttons on a stopped line, and
it follows the agents by itself.
[docs/workflow-api.md](docs/workflow-api.md).

**Who is doing what.** A pane whose agent has others working under it shows an
**Agents** button; it slides a panel in from the right listing the helpers it gave tasks
to, and each agent's own sub-agents, with what each is doing. In a pane's Chat, a chip
in its header ("3 sub-agents · 2 working") is there while the agent has sub-agents of
its own, for Claude Code, Codex, OpenCode and Antigravity alike: it opens a drawer
beside the conversation with a row for each (what it was asked, and its latest step),
and a row opens that sub-agent's own conversation, to read only. The **Watch** tab shows
every agent in a project as a row that says what it is doing, who is waiting for whom
where that is known, and what the agents and you say to each other as one thread, the
newest at the bottom. On a project layout,
**Lines** draws the message lines over the live panes.

## Looking after stations

From the Control Deck, right-click a station (or use the commands on any station):

| To | In the deck | Command |
| --- | --- | --- |
| Restart spandeck, keeping every terminal | Restart spandeck here | `spandeck restart [--station NAME]` |
| Update to the latest release | Update to the latest release | `spandeck update [--station NAME]` |
| Ask whether a newer spandeck is published (stations also ask once a day; `[update] check = false` turns that off) | Check for a newer spandeck now | `spandeck update --check` |
| Wake a sleeping machine | Wake it | `spandeck wake NAME` |
| Start spandeck where it is not running | Start spandeck there | `spandeck start NAME` |
| End every pane on a station | Close all panes here… | `spandeck pane close --all [--station NAME]` |
| Take a station out of the fleet | Remove this station from the fleet… | `spandeck fleet --remove NAME [--stop]` |
| Give a station another name | Rename… | `spandeck station rename NEW-NAME [--station NAME]` |
| Check a station's setup | Check this station | `spandeck doctor` |
| Get that check as a text you can share | Check this station, then Text to share… | `spandeck doctor --export` |

**Renaming a station** keeps it running: every pane, agent and terminal stays open, and
spandeck there restarts in place to take the name, as for an update. Layouts, pins, looks,
messages, stops and links between projects that named it follow it to the new name on
every station, and the old name still finds it for a year (an address an agent remembers,
`--station`, a bookmark). A name is letters, digits, `-`, `_` and `.`, and may not be
another station's, capitals aside. A station on a spandeck from before this lists the old
name as well, as a station that does not answer, until it is updated: the rename says
which stations those are. Its HTTPS address is its Tailscale name and does not change.
Editing `station =` in a station's `config.toml` and restarting it is the same rename.

**Reused names (0.4.46, #15).** At startup a station clears a stale
redirect from its own name. Other stations save the correction once they
verify the station answering under that name after the two-minute clock
allowance. Update the station serving the deck and each station that
remembers the old name. Reload the deck and reopen the pane. Valid old
bookmarks still work.

**The check as a text to share.** What `spandeck doctor` and "Check this station" say is
for you: it names the station, your folders, your Tailscale account and address, and what
a program printed. To report a problem, use `spandeck doctor --export`, or "Text to
share…" in the Station check dialog, which shows the text with Copy under it. It has
spandeck's version, the kind of machine, the day, and each check's state with a short
reason from a fixed list and numbers (versions, days left, counts). It has no name of a
station, user, project or pane, no path as it stands (`~/…/state`), no address, domain
name or URL, no key or token, no variable's name or value, and nothing an agent, a
session or a program said. It is put together from spandeck's own words and numbers, not
made by taking things out of the check, and it says at its top what was left out. Read
it before you share it all the same. The command ends with success when it has printed
the text, whatever the checks found.

A station that cannot reach GitHub is still updated: it asks the stations of your fleet,
takes the release from the closest one that has it or can download it (checked against
its published checksum there, and against that checksum again on arrival), and upgrades
as usual. A notice says where it came from. `spandeck doctor` on such a station says its
updates come through the fleet and which station supplied the last one.

- **Update** downloads the release on that station, checks it against its published
  SHA-256, and swaps it in. If the new version does not start properly, the station
  goes back to the old one. It then replaces the installed binary, so a reboot starts
  the new version.
- **Wake** sends wake-on-LAN packets. They reach only a machine on the same network as
  the station you send from, and only if that machine is set to wake on them.
- **Start** runs a command on the other machine over Tailscale SSH. It is off until you
  put `remote_start = true` in the config of the station that does the starting, and
  Tailscale SSH must be on for the machine being started. It starts the login service
  if there is one, else `~/.local/bin/spandeck daemon`.
- A station that is off stays in the list as unreachable. One that does not start at
  login is marked; fix that with `spandeck service --install`.
- **Close all panes** ends every agent and shell on that station, with everything they
  started, and takes them off the list. A conversation can be resumed later only where
  the agent saved one. Projects, layouts, history and the archive are left alone.
- **Remove this station from the fleet** closes its panes, then takes it out for good.
  Every station shares one fleet key, so the stations that stay get a new one and the
  key the removed machine held stops working. What that costs you:
  - Browsers signed in from other devices (a phone, a laptop) must sign in again. The
    one you remove from stays signed in.
  - A station that is off or unreachable at that moment keeps the old key until it is
    seen again, and is handed the new one then (for 30 days; after that, join it again
    and approve). Until then it shows as "not in this fleet", and the removed machine
    could still act on it.
  - A station that cannot be reached is removed from the fleet's side only: its panes
    keep running until someone stops spandeck there, and it cannot rejoin without a new
    approval.
  - Its AgentVault token stays on that machine and keeps working. Revoke
    `spandeck:<station>` on the vault's Tokens page.
  - With "Also stop spandeck there" (`--stop`), spandeck is stopped on that machine and
    no longer starts at login. The program and its state and config folders stay on
    its disk; the dialog says where.
  - Removing the station you are using is done through another station; if none can be
    reached it leaves by itself, and you remove it at one of the others afterwards.
  To put a station back: `spandeck fleet --join`, and approve.

## Agent programs

Right-click a station and choose **Agent programs and versions…** to see, for every
station, each agent program (Claude Code, Codex, OpenCode, Antigravity), its version, and
buttons to update or reinstall it. `spandeck doctor` shows the same on one station.

- Beside each version the dialog says whether it is the newest published: **✓ latest**,
  **2.1.330 available**, or **could not check** with why. Each station asks the place
  the program's own installer reads its newest version from (or `npm view` /
  `brew info` for a copy installed that way) when you open the dialog, and keeps the
  answer for three hours; **Check again** asks anew. Nothing is asked in the background,
  and starting an agent never checks for or installs an update. `[agents]
  check_latest = false` in a station's config turns the asking off there.
- **Update**, **Reinstall** and **Install** are jobs the station keeps: the row says
  what is running (`claude update`, and its last line) and how it ended ("Updated
  2.1.326 → 2.1.330", "Already the latest: 2.1.326", "Could not update: …" with what the
  updater printed). A row's buttons are greyed until its job has ended, on every
  device; a second press starts nothing. A job is given 15 minutes.
- After an update that changed the version, that program's idle agents restart into
  their conversations, and one in the middle of a turn restarts when the turn ends.
- From a terminal: `spandeck agents` lists every station's programs with the same
  marks; `spandeck agents update [AGENT] [--station NAME | --all] [--no-restart]`
  updates them and shows the same progress and outcome.

- spandeck tells four cases apart: **not installed**; **installed** (it answered when
  asked its version); **installed but not working** (it is there but exits with an error
  or cannot be run, and its own error line is shown); and **installed, but it did not
  answer** in five seconds (not known to be a fault; it is left running, never stopped).
- When a program is in several folders, the first copy that answers is used, not the
  first that exists. spandeck looks on `PATH`, then in `~/.local/bin`, `~/.opencode/bin`,
  `~/.cargo/bin`, `/opt/homebrew/bin` and `/usr/local/bin`.
- A pane started for a program that is not installed, or is installed but not working,
  installs it first, in the pane: it says what was found, shows the command, and
  Ctrl-C skips. Whether it worked is judged by the program answering afterwards.
- **First Codex install (0.4.46, #14).** The default installer skips
  interactive prompts so Spandeck starts the first session with the pane's
  settings. If an earlier installer opened your session, use `/permissions`
  → **Approve for me** for automatic review. Codex can still ask about
  potentially unsafe actions. Starting the pane again through Spandeck
  applies the rest of its launch settings.
- **Reinstall** in the dialog does the same from the Control Deck. Where the vendor
  supports it you can pick npm or Homebrew instead of the vendor's own install script,
  if that tool is on the station; the pick is remembered per station and per agent, and
  is what a pane uses too. Only you can do this: an agent cannot install or update.

| Agent | Install script (the default) | npm | Homebrew |
| --- | --- | --- | --- |
| Claude Code | `curl -fsSL https://claude.ai/install.sh \| bash` | `npm install -g @anthropic-ai/claude-code@latest` | `brew install --cask claude-code` |
| Codex | `curl -fsSL https://chatgpt.com/codex/install.sh \| CODEX_NON_INTERACTIVE=1 sh` | `npm install -g @openai/codex` | `brew install --cask codex` |
| OpenCode | `curl -fsSL https://opencode.ai/v2/install \| bash` | `npm install -g @opencode/cli` | `brew install anomalyco/tap/opencode-v2` |
| Antigravity | `curl -fsSL https://antigravity.google/cli/install.sh \| bash` | not offered | not offered |

These were read from each vendor's documentation and the package registries on
14 Nov 2026. On Windows each agent has a PowerShell line of its vendor's, except
OpenCode, which has none: there spandeck fetches OpenCode's own package itself, the
way OpenCode's install script does, so nothing else (npm, Git Bash) is needed. To use another command on one station, set it in that station's
`config.toml`; it then wins over everything:

```toml
[agents.codex]
install_cmd = ["sh", "-c", "your command"]
```

### The variables an agent starts with

An agent started from the deck has what your shell sets, as it would if you typed its
name in a terminal: when an agent starts, the station opens your shell the way a
terminal does (`$SHELL -l -i`, which reads `.profile`, `.bashrc`, `.zprofile`, `.zshrc`
and the like), takes the variables it ends up with, and starts the agent with them. So
a variable you add to `.bashrc` is there for the next agent you start, with no restart
of spandeck. An agent that is already running keeps what it started with: start it
again.

- The shell's `PATH` is the agent's. spandeck's own variables (`SPANDECK_…`) and the
  pane's terminal (`TERM`) are never the shell's to set.
- The order is: your shell, then `[pane_env]` in the station's config (below, under
  "Without Tailscale"), then what spandeck sets for the pane. Each wins over the one
  before.
- The values go to the agent's process and nowhere else: not into the database, a log
  or an answer of the API.
- The shell gets five seconds. If it does not answer (a shell file that waits for
  something), the agent starts with the station's own variables, as before 0.4.35, a
  notice says so, and the shell is not asked again for a minute. `spandeck doctor` has
  a line, "shell environment".
- `shell_env = false` in the station's `config.toml` turns it off. It is not done on
  Windows, where there is no such shell file, or for `csh` and `tcsh`.
- A plain shell pane is not given them: its shell reads its own files.

Mind what your shell files export. A key for a provider's API there (`ANTHROPIC_API_KEY`,
say) now reaches the agent, as it does in a terminal, and the agent may then bill that
key instead of your subscription.

## Adding a machine

The fleet screen ends in a tile with a plus sign: **Add a machine**. It installs spandeck
on another of your machines and brings it into the fleet without you opening a terminal
there. This section is the way over Tailscale; a machine that has none is added from the
same dialog with **Add a machine over SSH…** ([Without Tailscale](#without-tailscale)).

1. Turn it on once, on the station whose Control Deck you use: click the tile and choose
   **Turn it on**. It is off by default because it lets that station run commands on your
   other machines; only you can turn it on, and you can turn it off again from the same
   dialog. (`add_machines = true` in that station's `config.toml` does the same.)
2. Click the tile and pick a machine. It lists the Mac, Linux and Windows machines under
   your Tailscale login that are online and not stations yet (no phones or tagged
   machines). A Windows machine needs its OpenSSH server on (Settings, System, Optional
   features, OpenSSH Server; then `Start-Service sshd`), and you logged on there: a Windows
   station runs in your logged-on session.
3. Give your user name on that machine. If Tailscale SSH is on there, or the station
   already has an SSH key that works, nothing more is asked. Otherwise you are asked for
   the password. It is used for that one connection and is not saved or logged.
4. The station connects over SSH and runs the install script above: you see its output
   as it runs. spandeck is then started there, now and at login. A machine that cannot
   reach GitHub is sent the release by the station, over the same SSH connection: the
   station downloads the release for that kind of machine and checks it, or, if it cannot
   reach GitHub either, gets it from a station of your fleet that can, or, if none can
   and it is the same kind of machine, sends its own copy. The dialog says which.
5. The new station asks to join, and the tile shows its code with **Approve** and
   **Refuse**. Approve it, and the tile becomes the new station. **Its name in this
   fleet** is a box in the same dialog: it is filled with the machine's Tailscale name
   when the machine calls itself something else, or with a free name when a station
   already has that one; empty keeps the machine's own.

A machine that already runs spandeck but is not in this fleet has a tile of its own, with
**Add … to this fleet**. That does steps 3 and 5 only: nothing is installed, the station
there is made to ask, and you approve its code here. If it is in a fleet with other
stations, they come with it.

**Uninstall spandeck on …**, in a station's menu, is the reverse: the station is removed
from the fleet, spandeck is stopped there and no longer starts at login, and its programs
are deleted. Its history and settings stay on that machine, so adding it back picks them
up, unless you tick **Erase everything**. Your project folders are never touched.

If it does not work, the tile says why and what to do. The usual reasons:

| It says | Do this |
| --- | --- |
| SSH is not turned on | On a Mac: System Settings, General, Sharing, Remote Login. On Linux: install and start the SSH server. Or turn on Tailscale SSH there: `tailscale set --ssh`. |
| It did not accept that user name and password | Check both. The user name is the short account name (`whoami` on that machine). |
| It did not answer | The machine is asleep or off, or Tailscale is not connected there. |
| Tailscale is waiting for you to confirm this connection | Tailscale SSH asks you to sign in again before it lets the station connect. Open the address the dialog shows (it is at `login.tailscale.com`) and confirm: it goes on by itself, and waits four minutes. If that ran out: confirm, then **Try again**; Tailscale remembers it for a while. |
| It answered with a different SSH host key | If you reinstalled that machine, delete its line from `~/.local/state/spandeck/known_hosts`. If you did not, do not connect. |
| No release for its system | spandeck runs on macOS, Linux and Windows, on Apple silicon, arm64 and x86-64. |
| It could not reach GitHub | The machine needs internet access to download the release. |
| The install script failed | Its last lines are shown. Running the install command above on that machine shows the same. |

The station needs the OpenSSH client (8.4 or newer). `add_machine_cmd` in the config
replaces the SSH command, with `{user}`, `{host}` and `{known_hosts}` filled in; the
install script arrives on its standard input. The first time a machine is reached its
SSH host key is saved in spandeck's own `known_hosts`; your `~/.ssh/config` and
`~/.ssh/known_hosts` are not used. On a Mac nobody is logged in to, the login service
cannot be started over SSH: spandeck is started directly and starts by itself from the
next login.

## Without Tailscale

Where a machine cannot have Tailscale (a company laptop and a server you reach with
`ssh`, say), a station can show another station's Control Deck over your own SSH. Only
your home folder on the server is used: no root, no system service, and the server
needs no route to GitHub.

```mermaid
flowchart LR
    L["The machine you sit at<br/>spandeckd + its deck"] -- "your own ssh: keys, config, bastion<br/>no forwarding, nothing listening there" --> F["The server<br/>spandeckd in your home folder"]
    L <-- "Tailscale (if it has it)" --> R["The rest of your fleet"]
```

Install spandeck on the machine you sit at (a Mac, Linux or Windows) and start it.

**From the Control Deck** (a Mac or Linux): **Add a machine**, then **Add a machine over
SSH…**. Give the host and, if the server wants one, your password. The user name is
optional: left empty, the station connects as `ssh host` does, with the user name of your
`~/.ssh/config` for that host (the host may be a `Host` of that file), else your name on
this machine.
The station connects once with it, adds a key of its own for the link to
`~/.ssh/authorized_keys` there, installs spandeck there and opens the link. From then on
the link reconnects with that key and no password is kept. If the server takes no key,
the password is kept in the machine's keychain (macOS Keychain, or a Linux desktop's
Secret Service) and used to sign in again by itself, once: a password that is refused is
forgotten and you are asked. Where there is no keychain you are asked each time.

**Or in a terminal** there:

```
spandeck link add me@devbox            # the destination, as you would say it to ssh
spandeck link add -p 2222 -J me@bastion me@devbox     # ssh's own options come before it
```

It runs your own `ssh` once, with your `~/.ssh/config`, keys and bastion; if ssh asks
for a password, a code or whether to trust the host's key, it asks you. Then it:

- looks at the far machine, and where there is no spandeck sends the release for that
  kind of machine through the ssh session (your machine downloads it and checks it
  against its published SHA-256; the far machine downloads nothing) and installs it in
  `~/.local/bin` there. A spandeck that is there already is replaced only if you say
  yes;
- writes a config file there only if there is none;
- names the proxy and certificate variables your login shell there sets (`HTTPS_PROXY`,
  `NO_PROXY`, `NODE_EXTRA_CA_CERTS` and the like) and asks whether to copy them to
  `[pane_env]` in the far config, so that agents there have them (`--pane-env` and
  `--no-pane-env` answer in advance; the values stay on that machine);
- sets up start at login there by the first way that works without an administrator (a
  systemd user service with lingering, else one `@reboot` line in your crontab, else
  nothing: the link starts spandeck when you connect), and says which;
- adds the `[[link]]` to this machine's config, which the station running here takes
  up without a restart, and prints the address of devbox's deck on this machine.

That address is like `http://localhost:17400/#signin=…`. Open it in a browser on the
same machine within two minutes: it signs that browser in to devbox and is of no use
afterwards. devbox lists the browser under Access, where you can sign it out.

```
spandeck link list                   # each link: its port, how it stands, the far station, the round trip
spandeck link open devbox            # sign this machine's browser in to devbox again, and print the address
spandeck link signin devbox          # ssh wants your password: give it once, here, without it being shown
spandeck link join devbox            # devbox asks to join this machine's fleet: approve its code under Access
spandeck link down devbox            # hold the link closed
spandeck link up devbox              # open it again, or try now
spandeck link add --name devbox      # look at devbox again: offers a newer release, and what [pane_env] lacks
spandeck link remove devbox          # take the link out of this machine's config; devbox is not touched
spandeck link remove devbox --uninstall   # first stop and uninstall spandeck on devbox (--erase: its settings and history too)
```

**When ssh wants a password.** A link is always tried first as your own `ssh` would
connect: your keys, your agent, your own shared connection, and no question. On a
server that takes passwords only, the link then says "needs you", once: an entry in the
Inbox and a notice on this machine's desktop with a **Sign in** button. Sign in under
**Links** in this machine's Control Deck, or with `spandeck link signin devbox`. The
password is used for one connection and kept nowhere. That connection is spandeck's
own (never your `ControlPath`), and the link reconnects through it without asking again
until it is really gone: the machine slept, the network changed, or it restarted. A
wrong password is said and is never tried a second time by itself, since an account can
lock after a few. On Windows, whose `ssh` keeps no shared connection, sign in in a
terminal as before (`ssh me@devbox true`, then `spandeck link up devbox`).

On a station that has a link, or that a link reaches, a browser or a station that asks
to be let in must come over the link (or sign in with `spandeck cc` at that machine): a
request sent to `127.0.0.1` is refused there, because on a shared server any user could
send one. Under Access, each request says where it came from: over Tailscale, over the
link from a named station, or that machine itself.

**One fleet over the link.** `spandeck link join devbox` (or **Add to this fleet** under
Links) has devbox ask to join this machine's fleet. It shows a code; approve the request
with that code under Access, as for any station. From then on devbox is a station of
the fleet like one found over Tailscale: its panes are in this machine's deck, agents
on the two write to each other, stop-all reaches both. The machine that holds the link
is how the rest of the fleet reaches devbox, and how devbox reaches the rest: a home
server without Tailscale joins a Tailscale fleet this way, and two servers linked from
one laptop reach each other through it. While that machine is asleep or its link is
down, devbox is listed as unreachable. A link never joins two fleets into one: a
station that already has fleet-mates is refused by a fleet that has more than the one
station, so a fleet at work and a fleet at home stay two.

Stations never call each other through an HTTP proxy, whatever `HTTP(S)_PROXY` says;
releases, prices, tools and the vault still do.

`[pane_env]` is a table in a station's `config.toml`: variables set for every pane's
process on that station. An agent also has what your shell files set (see "The variables an
agent starts with"); `[pane_env]` is for what no shell file has, or for a station whose
shell cannot be asked, and it wins over the shell.

```toml
[pane_env]
HTTPS_PROXY = "http://proxy.corp.example:3128"
NODE_EXTRA_CA_CERTS = "/etc/ssl/corp-root.pem"
```

spandeck shows the names and never the values, which may hold a password; keep that
file readable by you alone.

By hand, instead of `link add`: install spandeck on the far machine yourself (for your
user; `~/.local/bin` is enough), and on the machine you sit at add to
`~/.config/spandeck/config.toml` and restart spandeck:

```toml
discovery = false              # this station does not look for stations through Tailscale

[[link]]
name = "devbox"                # how it is shown
port = 17400                   # the port on this machine for devbox's deck (left out: one is chosen and kept)
cmd  = ["ssh", "me@devbox"]    # your own ssh, with your own ~/.ssh/config, keys and bastion
```

What to know:

- If no station is running on the far machine, the link starts one. A link by itself
  never installs or updates anything there: only `spandeck link add` does, with you at
  the terminal.
- Nothing listens on the far machine for this, and SSH forwarding is not used. spandeck
  runs your `ssh` with forwarding off and, once the link is added, with `BatchMode`, so
  it never asks for a password behind your back. When `ssh` needs you (a password, a
  code, a new host key), `spandeck link list` says the command to run in a terminal.
- Any command that reaches a shell there works as `cmd`:
  `["docker", "exec", "-i", "box"]`, `["kubectl", "exec", "-i", "pod", "--"]`. Such a
  link is written by hand; `link add` works over `ssh`.
- Where nothing could be set up to start spandeck at login on the far machine, it is
  down after a reboot until your machine connects, and on a host that ends your
  programs at logout it ends when your last ssh session does. `link add` says so when
  that is how it stands, and `spandeck doctor` there says which way is in force.
- A link by itself shows you the far station's own deck. To have its panes in your deck
  and its agents write to yours, join it to your fleet: "One fleet over the link", above.
- Not built yet: adding a far machine that runs Windows, and adding over SSH from the
  deck where the machine you sit at runs Windows (use the terminal there).

## Local models

A station looks, once a minute, for model servers on its own machine (LM Studio, vLLM,
Ollama, oMLX and the like: anything that answers `/v1/models` on the ports they use)
and tells the fleet what it found. `spandeck models` lists each machine's servers and
models: each model's window, whether it is loaded, and whether it can be used from
other stations. Automatic discovery keeps a server bound to loopback local.

**Automatic discovery (0.4.45, #12).** Spandeck checks the machine's own
Tailscale address even when the same port refuses connections on localhost.
An oMLX model advertised there becomes available to the fleet after discovery.
Start or restart OpenCode after the list updates. Search for the model ID
returned by the server. Custom names in another machine's OpenCode settings
stay on that machine.

**Shared OpenCode models (0.4.43).** [Save a catalog](docs/shared-models.md)
once in Spandeck. In **Agent setup**, choose the OpenCode default and use
**Test vision** on an image-capable model. Every synced station keeps the
profile even if the serving station goes offline. The serving station must
be online to run the model. Its local allowlist controls which models it
serves. An oMLX server can keep listening on loopback. Agent setup and
`spandeck models` check availability for each saved model, including
permissions and the server's reported context limit. A missing saved
model stops launch and tells you how to choose another. **Remove saved
models** clears the catalog when you save for every station.

An **OpenCode** pane is configured for them by itself. Every model server the pane's
station can reach is a provider named for its machine, with all of its models, so a
model is `alpha/qwen3.8-27b`; they appear in OpenCode's own model picker. Your own
OpenCode settings are not written to. The model new OpenCode panes start with is set
under **Agent setup**. A resumed conversation can remember a different provider.

**OpenCode in Chat (0.4.45, #11).** Tap **Model** or send `/model` or
`/models` to search all profiles on the station by model or provider. Chat
labels the saved choice and the default for new panes separately. If the
saved provider is missing, choose a replacement in the list. Check the
provider in OpenCode’s terminal picker, confirm the model and any variant,
then send a message to save your choice in the same conversation. See
[shared models](docs/shared-models.md) for older panes and manual search.

For **LM Studio**, spandeck also works out the largest context window each model can be
loaded with in the memory that is free on its machine, by asking LM Studio's own
estimate (nothing is loaded for that), and tells OpenCode the window the model really
has: the one it is loaded with, else the largest that fits. The model a pane starts
with is loaded at that size if it is not loaded yet; `spandeck models load <model>
[--station <name>]` does the same for any model. spandeck never unloads a model and
never changes a model server's settings.

```toml
[local_models]
discover = true                              # false: only the endpoints named here
endpoints = ["http://127.0.0.1:9000/v1"]     # other servers to ask
fit = true                                   # false: no estimating and no loading
```

## Usage and cost

Each agent pane shows the model in use and how full its context is, in the strip above
its terminal. Click it, or choose **Usage** in the pane's menu, for the token counts
(input, output, cache read and write), a table per model, and an estimated cost.
**Usage** in the top bar adds up every station: per model, per project and per pane, for
today and for all time.

- The token counts are the agent's own: spandeck reads them from Claude Code's and
  Codex's session files and OpenCode's session database as they grow. Sub-agents are
  included, under the model that ran them. Antigravity records nothing spandeck can
  read, so its panes say "not reported by this agent". A conversation spandeck
  never followed is not in the totals.
- **Cost is an estimate at list prices.** spandeck fetches a public price list
  ([models.dev](https://models.dev)) once a day and keeps a copy, so it works offline.
  What you actually pay depends on your plan: a subscription is not billed per token.
  A model the list does not name is shown with its tokens and "no price".
- The context gauge uses the window size the session file states (Codex) or, when it
  states none, the one in the price list.
- A model is looked up by the id in the session file, under its provider; if that is
  not listed, by the id in lower case without a `[…]` suffix, a `provider/` prefix or a
  trailing date. Prices that rise above a context size (tiers) are not applied.

![Usage for the whole fleet: tokens and estimated cost per model, project and pane](docs/images/usage.png)

Advanced: `[prices]` in `~/.config/spandeck/config.toml` takes `auto = false` (never
fetch), `url = "…"` (another list in the same shape) and your own figures per model, in
dollars per million tokens, which replace the list's:
`[prices.model."claude-opus-5-5"]` with `input`, `output`, `cache_read`, `cache_write`.

## From your phone

**Attach a video in Chat.** Tap **+ → A photo or a file… → Photo Library**
and select your video. Keep the deck open until you press **Send**.
Up to ten files can wait with one message. The station stores them in
the pane's private attachment folder and removes them when the pane
closes. Reloading loses unsent file selections. The agent needs its
own tools to inspect a video. Older stations still limit Chat to
64 MB per file. You can use **Files → Upload** on those stations.

**In 0.4.41.** The keyboard button beside the terminal command field folds
the field away and brings it back. Return adds a line on touch screens.
Use Send, ⌘Return or Ctrl+Enter to submit. Draft text stays in this browser
tab through a reload. Attachments still require the open page. In the compact
Chat bar, look under **+** for Model if its button is hidden.

Select text to copy it. Use the platform’s usual Cut, Copy and Paste actions
in editable fields. Terminal output is read-only. On a Mac, Control+C still
goes to the terminal program. In a web pane, Cut needs both a successful
clipboard write and the same editable selection when the station responds.


Open any station from a phone on your Tailscale account: `spandeck cc --qr` shows a QR
code for it. Approve the phone once, as above. Then you can:

- see what needs you first (approval requests with Allow and Deny, agents that wait), then
  your sessions, the one that changed last first, with a dot on those that have said
  something you have not read; **By station** shows every station with all its controls;
- open an agent and read its conversation: what was said as text, the tool calls folded
  into one line you can open, an approval as a card, and a message box (**+** sends a
  photo or a file). Every agent has a conversation: its own saved one where the station
  can read it, else one made from the pane's screen. Shells open as their terminal;
- change the model or the effort of the agent you are talking to with **Model**, under
  the message box: for Claude Code its usual choices, for Codex the models Codex itself
  lists on that station, each with its own effort levels; **Other…** takes any name;
- switch to **Terminal** for the pane itself: type or dictate a message and press Send,
  tap **Keys** for Esc, Tab, arrows, Enter, Ctrl-C and Paste, or tap the
  phone pane's name for **Fit to screen**. Check who else is using the
  terminal before taking its size.
- start an agent or a shell on any station with **+ New session**; stop a turn or the
  fleet.

While the keyboard is up, and on a phone held on its side, a conversation gives its room to
the words: its bar becomes one row (back, state, name, the next pane that needs you, the
menu), the message box grows to three tenths of what is in sight and then scrolls inside
itself, and Send stays where it is. An approval keeps its reason, **Allow** and **Deny**
in sight while you type the reason. Return starts a new line on any screen used with a
finger, a folding phone opened out included; **Send** sends, and so does Ctrl or Cmd with
Enter. Such a screen also keeps finger-sized buttons and your reading size when it is
wider than a phone. A menu never runs past the screen: it scrolls inside itself.

On such a screen (a folding phone opened out), a layout gives the pane you are typing in
all of its room while the keyboard is up, and the other panes are back when it goes down;
and where the panes of a layout would be narrower than 300px each, they are shown one at
a time with a tab for each, as on a phone. Where a pane would be left less than that
beside the **Files** panel, on any screen, Files takes that pane's room and gives it back
when it is closed. **Watch**, where it is short (a phone on its side, a short pane of a
layout), is two tabs, **Agents** and **Conversation**.

<p>
<img src="docs/images/phone-list.png" width="300" alt="The deck on a phone: what needs you first, with Allow and Deny, then your sessions">
<img src="docs/images/phone-terminal.png" width="300" alt="A terminal on a phone in 0.4.40, before the shortcut row moved under Keys">
</p>

On a computer a pane's title bar has **Chat**, which shows the same conversation in place
of the terminal.

**Dictation and recording.** Tap the mic once, wait for the timer, speak
and tap again. Or hold it until the timer appears, speak and release.
The result replaces selected text or goes at the cursor. Review it before
pressing **Send**. Tap **×** to cancel. You can also dictate directly
into the text field with your phone keyboard.

On a secure deck, the mic prefers an available station with a configured
`[speech]` command. It sends the audio there for transcription. The meter
shows the input level when supported. Recordings stop after one minute.
The command must handle the browser's audio format, typically MP4 or WebM.
If your transcriber needs WAV, configure a wrapper that converts the input
before transcription. Without a recording station the mic uses browser
dictation where available. That service can process speech off-device.

If the station is busy the deck waits and tries again. If transcription
fails, **Retry** reuses that clip on the same station for up to a minute.
The clip stays in page memory during that time. Starting again or leaving
the editor can discard it. Cancelling a request ignores late results.
A station program already running may finish in the background.

**HTTPS, and the deck saved on your phone.** Where Tailscale gives the machine a
certificate (HTTPS certificates switched on for your tailnet, in Tailscale's admin
console under DNS), a station also serves its deck at
`https://<machine>.<tailnet>.ts.net:7392/`; the plain address keeps working. On macOS and
Windows that happens by itself. On Linux Tailscale gives the certificate only to root or
to a user it was told to trust: the deck offers **Turn on secure access (HTTPS)** in the
station's menu, which asks for your password on that machine once and runs one command
with it (`sudo tailscale set --operator=<you>`; the password is not kept). Turning HTTPS
on publishes the machine's Tailscale name in the public certificate-transparency logs;
the machine is still reached only from your tailnet. `[web] https = false` in
`config.toml` turns it off.

Open the HTTPS address on the phone and choose **Add to Home Screen**: the deck is then
kept on the phone and opens even while that station is off.

**When a station stops answering**, a deck that is open (or the saved one, when it is
opened) lists the other stations of the fleet that answer, fastest first, and carries on
through the fastest after five seconds unless you pick another or are writing; what you
were writing stays. When the first station is back the deck offers to go back. A page
loaded over plain HTTP can do this through any updated station; a page loaded over HTTPS
only through a station that has HTTPS too, so turn it on at two stations at least.
`[flags] page_failover = false` turns it off at a station.

(`tailscale serve --bg 7391` still works as before, with the browser's device no longer
checked against your Tailscale login, since every caller then comes from localhost.)

A station can only be reached while it is awake. spandeck keeps it awake while an agent
is working. To keep it awake whenever spandeckd runs, add `stay_awake = true` to
`~/.config/spandeck/config.toml`.

## What it does

| Area | What works |
| --- | --- |
| Chat attachments (0.4.47, #16) | Send up to ten files of 2 GiB each to a local or remote pane. See progress and speed, cancel or retry. |
| Station names (0.4.46, #15) | Open a local or online station by its exact name even if a saved rename points elsewhere. |
| OpenCode in Chat (0.4.45) | Search the station’s model list and replace a missing provider in the same conversation. |
| Chat (0.4.44) | Codex history shortcuts no longer open a question. Reopening a prompt shows its contents again. |
| Agent sign-in (0.4.42) | Choose the agent station, this device or manual instructions. The station option depends on the CLI and its return address. |
| Release preparation (0.4.42) | CI builds five packages. The tag workflow verifies and attests them before publication. |
| Pair projects (0.4.42) | New process instructions handle both Windows and Unix line endings. |
| 0.4.41 | Compact touch details and sidebar, reading mode, expandable command and shortcut rows, earlier terminal output after fitting, microphone timer and recording recovery. |
| More in 0.4.41 | Clipboard protection, local link preservation, safer project registration and task reports, workflow templates and save checks, Antigravity session lookup, activity, handover and storage views. |
| Daemon | Panes survive client disconnects. An upgrade replaces the daemon in place and keeps every terminal (`spandeck upgrade <binary>`), and undoes itself if the new version fails its health check. After a crash or reboot each agent resumes its conversation by session id. |
| Agents | Claude Code, Codex, OpenCode and Antigravity, each through its own adapter. States, session capture, remote approval of permission prompts where the program can be held (Claude Code and Codex), stuck detection, pause / stop / kill. Install and update them from the deck. An agent starts with the variables your shell files set, read when it starts. |
| Projects | `.spandeck/project.toml` in the repo. Opening a project restores its panes. |
| Fleet | Add a machine from the deck (SSH in, install, start, ask to join), over Tailscale or over plain SSH with a password. Rename, update, restart, remove and uninstall stations from the deck. Discovery over Tailscale, one deck for every station, attach through the station you opened, stop-all with three honest states (requested, confirmed, unreachable). |
| Working together | Messages as records (`send`, `inbox`, `reply`, `ack`) through an MCP server; delegation with task records; worktree per writing helper; checkpoint and diff; sign-off bound to a commit; the review loop; a project's workflow (who hands work to whom, held to by the station; review rounds and minutes counted for each job along a review line, with more rounds when you allow them; shown as it is used); shared project memory; session archive with `recall`. |
| Standing orders | Rules and guidance at five layers. Rules are enforced by hooks and shown as enforced only where the agent can really be blocked. |
| API keys | Optional [AgentVault](https://github.com/michaelbaker-dev/agentvault) integration: agents use keys through the vault and never see them. See `docs/vault.md`. |
| Usage | Model, tokens and context per pane; totals per station, project and model for today and all time; cost estimated from a public price list fetched daily. |
| Station check | `spandeck doctor` and "Check this station" say what is set up and what is not. `spandeck doctor --export` and "Text to share…" give the same check as a text for an issue, with every name, path, address and key left out. |
| Performance | One page for the fleet, the same from any station: a sentence per station, request and link timings, restarts and why, clocks that differ, and each machine's Tailscale key expiry with warnings at 14, 7, 3 and 1 day. |
| Files | A file browser for every station: preview, upload, download, a trash, copies between stations. |
| Tools and roles | Tools for agents installed and versioned across the fleet; a role library whose prompts you can read and change. |
| Local models | Automatic discovery including Tailscale-only servers (0.4.45) and, in 0.4.43, a saved OpenCode catalog, per-model availability, image support and private inference across stations. |
| Web browser | A browser on a station, shown and used in a pane of the deck: address box, mouse, keyboard, copy and paste, uploads from your device, downloads to the station and on to your device, and the page's sound with its picture as one stream when you turn it on. For you alone; no agent has it. |
| Looks | Themes for the deck, a layout or a pane. |
| Phone | The whole deck on a phone, saved to the home screen, with a conversation view, dictation, failover and, in 0.4.43, position recovery across terminal redraws. |
| Windows | A Windows PC is a full station (not code-signed yet). |
| Agent setup | Set MCP servers, skills, permissions, default model and effort across stations. Run a command (`/login`, `/model …`) in one agent or all of them. The first Codex session after automatic installation uses these settings too (0.4.46, #14). |

## Not verified

**Large Chat attachments (0.4.47, #16).** A phone-sized Chromium
session uploaded a 220 MiB sample directly and via another station,
including a transfer between two Linux machines. The receiving station
verified the bytes and the agent's path. A local 2 GiB transfer passed
and the browser rejected one extra byte. These were synthetic files.
The native iPhone Photos picker, iCloud downloads, backgrounding Safari,
video decoding by agents and large transfers to macOS or Windows
stations still need hands-on verification.

**Reused names (0.4.46, #15).** Tested a saved rename chain with
isolated Linux stations, including an observer restarting while its peer
was offline. Chromium opened two local panes and a valid old bookmark.
A separate browser replay checked both Chat composers with stale and
corrected fleet responses. Affected macOS hardware was repaired manually
on 0.4.45. Automatic repair on macOS and Windows remains unverified.

**First Codex install (0.4.46, #14).** A clean Linux arm64 station
installed Codex 0.179.0 with the vendor script. At sign-in it had one
Codex process with `--approve-for-me` and the Spandeck MCP command.
A test installer exercised automatic and on-request approval in real
panes. Fresh macOS and Windows installs and a signed-in turn after a
fresh install remain unverified.

**Automatic discovery (0.4.45, #12).** Tested two isolated Linux arm64
stations with a simulated Tailscale interface and a replay of a real oMLX
listing. The next scan found the added model and a new OpenCode 2.6.4 pane
on the other station listed both. Separately checked the live listing from
a second machine and verified both IDs with its OpenCode in a temporary
home. The updated discovery code has yet to run on the serving Mac.
No large model was loaded for this test.

**OpenCode picker (0.4.45, #11).** Tested Chat at 390 × 844 in
Chromium with a stand-in agent. Separately tested OpenCode 2.6.4 on Linux
arm64 with an isolated test endpoint, including a new pane, a resumed
conversation with a missing provider and a restart after the next message.
Physical phones, live inference and other OpenCode versions remain unverified
for this flow.

**Codex in Chat (0.4.44).** Checked the history indicators against
a live terminal and tested sending on an isolated station with a
stand-in agent. Reopening a prompt was tested in Chromium at phone size.
A physical phone with the updated station and a live Codex send while
navigating history remain unverified.

**Shared OpenCode models (0.4.43).** Tested OpenCode on two Linux arm64
stations over Tailscale with a real macOS oMLX backend reached through a
temporary SSH forward from the serving test station. Both read text-free
images. The guest kept its six profiles over an offline restart and answered
again after reconnecting. Two Linux machines also read generated images
directly through both live oMLX model routes. Separate guest and serving
test stations also passed an OpenCode image request on each route with a
temporary loopback adapter to that backend. Tested profile recovery
after upgrade, an import from a stale station, and offline starts with the
import file removed. Running the new serving daemon directly on macOS,
a Windows client, and a cold load from external storage remain unverified.

**Phone terminal (0.4.43).** Tested split and delayed history redraws
with touch emulation in Chromium on Linux. The CI jobs use a simulated
phone. A physical phone check remains outstanding.

**Windows scenarios (0.4.43).** The file and idle snapshot checks passed
on Linux. The Windows CI job reports the native command shell, path and
snapshot scenarios separately from its required suite.

**Agent sign-in (0.4.42).** Tested browser requests from the Linux
Claude Code and Codex CLIs and the printed Google link from Antigravity
with temporary profiles. Chromium tests covered a local callback through
two linked test stations and a wrapped Google link on a simulated phone.
Live provider approval, MFA, organization SSO,
macOS launch behavior and physical iPhone and Duo screens still need
verification. A provider may require a separate browser or device code.

**Windows and clipboard (0.4.42).** The Windows checks cover generated
pair instructions and stopping an upgraded station. A browser clipboard
test now waits for Chrome to clear the selection before confirming a
delayed cut. Manual Windows desktop testing remains outstanding.

**0.4.41.** During candidate testing on Linux ARM64, the 543 workspace tests, 32 focused
browser and station checks, and five live canary checks passed. The
canaries cover Claude Code, Tailscale and a linked pair of stations.
Chromium tests use simulated safe areas and keyboard sizes.
Recording trials use synthetic input, a test transcription command and
simulated browser recognition events. These checks cover controls, draft
insertion, interruptions and cleanup. Verify speech accuracy, permission
prompts, native keyboards, backgrounding and rotation on the actual device.

The Duo and phone checks use simulated viewports, cutout insets and
keyboard heights in Chromium. Native Apple selection,
dictation, clipboard permissions, real fold transitions and installed Safari
web apps still need device checks. The new Antigravity lookup uses an index
fixture. Live account parity and real cross-volume transfers on each OS
remain open. A move cannot lock other programs out of the source folder.


- **macOS**: the vault token is kept in a file readable only by you, not in the keychain.
- **Codex**: its adapter follows the published hooks reference and is fixture-tested
  only. The enforcement table shows Codex rules as guidance until a live canary runs.
  Codex also needs its hooks trusted once with `/hooks`.
- **Adding a machine**: tested with the real OpenSSH client against a test SSH server on
  the same machine, and with stand-ins for Tailscale and the release page. It has not
  yet installed spandeck on a second physical machine, used a real password login, or
  met Tailscale SSH or macOS Remote Login.
- **Renaming a station**: tested with three and four daemons on one machine, where
  every station is at one address and a different port. It has not been run across two
  machines, on a Mac or on Windows (there the daemon is started again by the pane host
  instead of replaced in place), or with a real station on 0.4.19 in the fleet: a
  station with `rename = false` stands in for one. Tailscale SSH's "additional check"
  is a stand-in that prints what Tailscale prints; the real one has not been met.
- **Removing a station**: tested with three daemons on one machine. "Also stop spandeck
  there" has not been run against a real login service on any system (systemd, launchd
  or the Windows Scheduled Task), and ending a pane's whole session has not been tried
  on a Mac.
- **Without Tailscale (a link, and `spandeck link add`)**: tested with two daemons on one
  machine. The link's carrier in the tests is not SSH, and `link add` is tested against
  a stand-in: a script named `ssh` that runs what it is given in a shell with a
  throwaway home folder, with stand-ins for `crontab`, `systemctl` and `loginctl`.
  Neither has been run over a real `ssh` to a real `sshd`, with ssh asking for a
  password, a code or a host key, through a bastion, on a company network, behind a
  real proxy, with a login shell other than `sh`, against a real crontab or a real
  systemd user service, with a Mac as the far machine, or with a Mac or a Windows PC as
  the machine you sit at (the Windows side is type-checked only).
- **Add a machine over SSH, from the deck** (0.4.33): tested against a stand-in `ssh`
  and a stand-in keychain, and in a real browser. Not yet run against a real `sshd`, a
  Mac's login keychain from a station started at login, or a real Secret Service.
- **The variables an agent starts with** (0.4.35): tested with a real `bash` and a
  throwaway home folder on Linux, and seen on one Linux station with the owner's own
  files. Not run with `zsh` or `fish`, on a Mac, or with a real agent program reading
  a variable it needs.
- **A web browser in a pane** (0.4.37): run on one Linux station with the Chromium that
  Playwright installs, without its sandbox, against pages served on that machine and
  one public site, in a desktop browser and a phone-sized one: clicks, typing (accents
  and Japanese), paste, scrolling, a finger's tap and drag, Back and Forward, a link
  that opens a new tab, a page's question, a file sent to a page, a file saved and
  fetched to the device, copy from a page into a shell pane and from a terminal into a
  page, a film and a picture drawn, a layout beside a terminal, an upgrade in place and
  a restart; and, with two daemons on one machine, a browser on one used through the
  other. Downloading a browser was run for real once, on Linux arm64 (Chrome for
  Testing 159, then started without its sandbox); the test uses a stand-in for
  Google's list and for Chrome. The download has not been run on a Mac or on Linux
  x86-64, nor on a machine that lacks the system libraries Chrome needs. The
  administrator's command for the sandbox was only parsed by the system's own checker
  (it needs a password to run): it has not been seen to give a browser its sandbox. Not run: a packaged Chrome with its sandbox, a Mac station, a real phone or
  iPad (their keyboard and pinch), sites that need sign-in beyond the one the owner
  tried, and long films. Not built on Windows.
- **A project's workflow**: run in the automated tests (the station's record and its
  refusal of a message no line allows, with stand-in agents; the diagram drawn, joined and
  saved in a real browser on one machine). Not seen: with real agents (whether Claude Code
  or Codex, refused a message, does the sensible thing next), dragging by finger on a
  phone or tablet, a project with more than a handful of agents, or a project on another
  station than the one the deck is opened at. **Its rounds and minutes, and the strip**
  (new in 0.4.40): the count, the refusal at a limit, the notice, a new job
  starting the count again and the rounds you allow were run with stand-in agents on one
  station; the minutes by ending the station and starting it with its clock moved two
  minutes on, not by waiting a minute out; the strip, its two buttons and the lit line in
  a real browser on one machine, at a computer's width and a phone's. Not seen: real
  agents (whether they keep to rounds they are told are counted, what they do when a
  hand-over is refused at a limit, and whether a lead gives work as a task), a real phone,
  a project on another station (the strip is then up to five seconds behind, and your
  message from that station's deck was not tried as a new job), Windows.
- **A role given to a running pane**: run in the automated tests (the station's call, and the
  chip pressed in a real browser, with a stand-in agent). Not seen with a real Claude Code or
  Codex: whether an agent in a long conversation keeps to a role it is given part-way.
- **Sound in a browser pane**: the design was tried between real machines before it
  was built (a Linux station and a Mac station, each sending; Chrome, Safari on a Mac
  and Safari on a phone, each playing), and there the sound and the picture arrived
  within a few hundredths of a second of each other. As built into spandeck it has run
  in the automated test only (one machine: a station's Chrome sends a page's note and
  moving picture, and a browser showing the deck plays both). Not seen: the built
  feature on a phone, from a Mac station, or between two machines; the home-screen
  app; a device that slept and woke; a real film; a site's protected video (expected
  black or silent); whether a station with loudspeakers stays quiet while a page
  plays; a station's processor during a long film.
- **New in 0.4.40** (what a review of 0.4.39 found; `DECISIONS.md` has the
  list): every change was run in the automated tests on the building machine only. The
  screen sizes are a review's figures for a folding phone and a phone, in a desktop
  browser with a touch pointer switched on and the keyboard stood in for by a shorter
  view: no phone, folding phone or Safari has shown any of it. Codex's own list of models
  in the Model sheet was built from the shape of a real Codex's file and never sent to a
  real Codex. The count of running tasks was corrected from the two forms found in one
  real Claude Code session; other forms may exist. Not checked in a browser at all: the
  Workflow button's ellipsis in Watch, a browser pane's address box in a short bar.
  A fault of 0.4.39 is fixed in the test browser only: on a phone's terminal a finger's
  drag over a full-screen program (Claude Code, an editor) did not reach the program.
  Whether a real phone showed that fault, or shows it gone, has not been seen.
  The station check as a text to share was made by test stations on the building machine
  (Linux), at the command line and in a desktop browser at a computer's and a phone's
  size. Not run: on a Mac or on Windows (where a path's shape has other folders), on a
  station in daily use, for a station asked through another station's deck, or on a real
  phone; and no text made by it has been put in an issue. A version or a path's shape is
  kept by a rule, and the rules were tried on made-up values, not on every program's.
- **Phone**: used daily on an iPhone and a folding phone; the automated tests run in a
  phone-sized desktop browser. Dictation with the 🎤 button has not been tried on any
  device.

## More documents

| Document | What it is |
| --- | --- |
| [DECISIONS.md](DECISIONS.md) | Every decision and guarantee, with the owner's words. It wins over this file. |
| [SECURITY.md](SECURITY.md) | What spandeck trusts, and how to report a vulnerability. |
| [docs/vault.md](docs/vault.md) | Using API keys through AgentVault. |
| [docs/tools-api.md](docs/tools-api.md) | The calls behind Tools for agents. |
| [docs/roles-api.md](docs/roles-api.md) | The calls behind the role library. |
| [docs/workflow-api.md](docs/workflow-api.md) | A project's workflow: the record, the calls, what is held to. |
| [docs/conversation-api.md](docs/conversation-api.md) | The calls the Chat view is built on. |
| [docs/measurements.md](docs/measurements.md) | What was measured, when, and how far to trust it. |
| [AGENTS.md](AGENTS.md) | Rules for agents working on spandeck, and how a release is made. |

## Security

spandeck runs agents that can run commands, so read `SECURITY.md` before exposing a
station. In short: it listens on localhost and your Tailscale address only, trusts only
your own Tailscale login, and treats everything an agent or another station says as
data. Report a vulnerability privately through the repository's Security tab.

## Layout

```
crates/terminal   PTY, server-side screen, snapshots for late joiners      (platform code: pty.rs)
crates/agents     one adapter per agent: normalize hooks, reply, install, detect
crates/archive    session files: follow, normalise, scrub, search
crates/core       the daemon: panes, hooks, projects, tasks, relay, orders, fleet, setup
crates/web        HTTP + WebSocket API, the gateway to other stations, the Control Deck assets
crates/cli        the `spandeck` binary, the MCP server, the scriptable fake agent, scenario tests
```

## Tests

Tests exist where spandeck can break: the terminal, each agent integration, the
Guarantees, the link between stations, and upgrades.

```sh
scripts/check.sh            # every change: format, lint, tests. Budget 90 s (30 to 70 s today)
scripts/canary.sh           # live: real Claude Code in a pane; spends a little quota
cargo test -p spandeck --test soak --release -- --ignored    # nightly: 50 streaming panes
```

| Kind | Where |
| --- | --- |
| Replays of real terminal sessions against saved screens | `crates/terminal/tests/replay.rs`, `recordings/` |
| Hook payload fixtures per agent version | `crates/agents/fixtures/`, `tests/fixtures.rs` |
| Scenarios with a scriptable fake agent, one per Guarantee | `crates/cli/tests/phase*.rs` |
| Network simulation of the message relay (Turmoil) | `crates/core/tests/relay_sim.rs` |
| Property tests (dedupe, task states, secret scrubber) | `crates/core/tests/properties.rs`, `crates/archive/src/scrub.rs` |
| Browser smoke tests | `crates/cli/tests/phase2.rs`, `phase5.rs`, `agent_setup.rs` |
| Live canary and handoff | `--ignored canary`, `crates/terminal/tests/handoff.rs`, `phase1.rs` |

A test needs a reason: a Guarantee, a phase's acceptance criterion, or a bug that
happened. Record more terminal sessions with `cargo run -p spandeck-terminal --example record`.
