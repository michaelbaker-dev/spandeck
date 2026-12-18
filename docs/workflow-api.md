# The workflow API

The station side of a project's workflow (`DECISIONS.md`, "A project's workflow": the record and
who may hand work to whom; the station keeps the rounds and the minutes; shown as it is used).
The code is `crates/core/src/workflow.rs` (the record, its checks, what agents are
told, the count of review rounds, the calls) and two places in `crates/core/src/messages.rs`
(may this agent write to that one, asked before a message is stored; and which line it passed
along, said after). The deck's diagram and its strip (`crates/web/assets/workflow.js`) use
these calls and no others.

## The model in seven lines

- **A workflow** says, for one project, which agent pane hands work to which, who the one writer
  is, and a few limits. It is set by the owner, from a diagram.
- **It is a table of the project's file** (`[workflow]` in `.spandeck/project.toml`), so it
  travels with the repository as the panes and layouts do. A file without one behaves as before
  there was one.
- **One thing is held to by the station: the lines.** Where a workflow's shape is not `free` and
  it has at least one line, an agent's message to another agent of the same project is delivered
  only along a line.
- **And, along a `review` line, the rounds and the minutes.** The station counts them, and once
  the rounds are done or a round has run over its minutes it hands nothing more on for review
  along that line, and tells the owner. A count is a job's: it starts again with each new job
  given to the agent whose work is reviewed. The owner may allow a line more rounds
  (`workflow.allow`), and a changed `workflow.set` starts every count again. Neither agent on a
  review line can do any of these.
- **The rest is recorded and told**: the writer. Nothing on the station acts on it. The check is
  recorded and never run.
- **Every string in the record is data.** A name is checked to be a name; the check is any text
  of one line and is never put into what an agent is told. What agents are told is written by
  the station from the record's names and numbers.
- **Setting it is the owner's alone.** An agent has no call about it; it is told what holds for
  it in a note.

## The record

```json
{"shape": "pair", "writer": "dev", "rounds": 3, "minutes": 20, "check": "cargo test",
 "line": [{"from": "dev", "to": "codex", "kind": "review"},
          {"from": "plan", "to": "dev", "kind": "hand"}]}
```

| Field | |
|---|---|
| `shape` | `free`, `pair`, `pipeline` or `lead`. What the deck draws. `free` when not given. Only `free` means something to the station: its lines are held to by nobody. |
| `writer` | Optional. The one pane meant to edit the code, by its name. Recorded and told; not enforced. |
| `line` | At most 64. Each `{from, to, kind}`. Left out when empty. |
| `line[].from`, `line[].to` | A pane's name in this project (letters, digits, `-`, `_`, `.`; 64 at most), or `you`, the owner. Not the same one twice. A name need not be a pane that is running. |
| `line[].kind` | `hand`: `from` may send to `to`. `both`: either way. `review`: `from` sends work and `to` owes a verdict; messages go both ways. |
| `rounds` | Optional number. Review rounds at most, along each `review` line. Counted and held to where the lines are (below); recorded and told otherwise. |
| `minutes` | Optional number. Minutes a round at most: from work handed for review to its answer. Timed and held to as the rounds are. |
| `check` | Optional. A command of one line, 400 characters at most. Recorded only: never run, and never told. |

In the project's file:

```toml
[workflow]
shape = "pair"
writer = "dev"
rounds = 3

[[workflow.line]]
from = "dev"
to = "codex"
kind = "review"
```

A record in a file that is not one (a kind from a later version, a name that is no name) is
shown by `workflow.get` as `workflow: null` with `problem`, and holds nobody to anything.

## Rules that hold for every call

- **`workflow.set` and `workflow.allow` are the owner's only**: refused (`denied`) to an agent
  (a pane's token), to the read-only caller and to a station acting for itself. `workflow.get`
  is for the owner and the read-only caller, and refused to an agent and to a station acting
  for itself.
- **Another station is reached as everywhere**: `peer.call {station, method, params}`, the
  owner's request passed on. The calls go to the station the project is on.
- **Is the station new enough?** `station.info` has `"workflow"` in `caps`. A station without it
  knows neither call and holds nobody to a line. `"workflow_allow"` says it has
  `workflow.allow` and starts a count again with a new job.
- **Text is data** for whoever shows it: names, roles and the check are shown as text, never as
  HTML.
- **Errors** are `{code, message}`; `message` is a sentence for the owner.

## Events

`project.updated` (with the project) when a workflow is set, changed or taken away: the event a
saved layout gives. Ask `workflow.get` again.

`workflow.passed` (with the project and the sender's pane; `{from, to, line: {from, to}}`) when
an agent's message has passed along a line of a workflow that is held to; and with `{}` when a
round has run over its minutes. Ask `workflow.get` again. Like every event it goes to the
owner's clients on this station only: a deck that shows another station's project asks every
few seconds instead.

In the ship's log, never with what was written:

- `project.workflow` (`{saved, shape, lines}` or `{removed}`);
- `workflow.refused` (`{from, to}` with the pane: who was refused writing to whom; and `limit`,
  `rounds` or `minutes`, where a limit refused it and not a missing line);
- `workflow.round` (`{from, to, round, what}`: the line's two ends, the round's number, and
  `began` or `answered`);
- `workflow.limit` (`{from, to, limit, round}`: a review line came to a limit, `rounds` or
  `minutes`; written each time a line comes to one, when the owner is told);
- `workflow.again` (`{from, to, by, what}`, with the pane the job was given to: the line's count
  started again with a new job; `by` is who gave it, `you` or an agent's name, and `what` is
  `message` or `task`);
- `workflow.allowed` (`{from, to, rounds, more}`: the owner allowed the line `rounds` more;
  `more` is all that is allowed on top of the workflow's number in this count).

## The calls

### `workflow.get {project}`

```json
{"station": "studio", "project": "demo", "enforced": true, "counted": true,
 "workflow": {"shape": "pair", "writer": "dev", "rounds": 3,
              "line": [{"from": "dev", "to": "codex", "kind": "review"}]},
 "live": {"since": 1797530000000, "now": 1797530600000,
          "has": {"name": "codex", "from": "dev", "at": 1797530590000},
          "lines": [{"from": "dev", "to": "codex", "kind": "review",
                     "at": 1797530590000, "by": "dev",
                     "round": 2, "open_since": 1797530590000, "stopped": null,
                     "verdict": {"at": 1797530400000, "by": "codex", "message": "m-01…",
                                 "text": "two blockers: …"}}]},
 "panes": [{"name": "codex", "role": "critic", "pane": "p01…", "running": true, "helper": false},
           {"name": "dev", "role": "builder", "pane": "p02…", "running": true, "helper": false},
           {"name": "plan", "role": null, "pane": null, "running": false, "helper": false}]}
```

`workflow` is `null` when the project has none. `enforced` says whether its lines are held to
(a shape other than `free`, and at least one line). `counted` says whether its rounds and minutes
are counted (held to, and at least one `review` line). `live` is below; `null` where the lines
are not held to. `panes`: the project's agent panes that are
running, by name, then the agent panes its file defines that are not started (`running: false`,
`pane: null`). `helper` is true for a pane `delegate` started. A pane that runs no agent is not
listed. `not_found` for a project this station does not have.

#### `live`: the workflow as it is being used

What the station has seen pass along the lines since the owner last set the workflow. It is read
only, and reading it writes nothing. It counts messages from one agent of the project to another
(the messages the lines are held to): nothing to or from the owner, so a line with `you` at an
end has `at: null` always.

| Field | |
|---|---|
| `since` | When the owner set the workflow as it is, in milliseconds: the counts are from then. `null` for one set before the station counted. |
| `now` | The station's clock when it answered. Ages are worked out against it, not against the reader's clock. |
| `has` | `{name, from, at}`: the agent a message last went to along a line, who sent it and when. `null` when nothing has passed. It is who was last handed work, not a claim that the agent is working. |
| `lines` | One for each line of the record, in the record's order. |
| `lines[].from`, `to`, `kind` | The line, as in the record. |
| `lines[].at`, `by` | When a message last passed along it, and which end sent it. `null` when none has. |
| `lines[].round` | `review` lines only, as are the rest. The rounds begun in this count. It can pass `limit`: the result of a task is delivered at a limit, and counted. |
| `lines[].limit` | The rounds the line may use in this count: the workflow's `rounds` and `more`. `null` where the workflow names no number. |
| `lines[].more` | The rounds the owner allowed on top of the workflow's number in this count (`workflow.allow`). |
| `lines[].again` | `null`, or the job this count began with: `{at, by}`, `by` being `you` or the name of the agent that gave the task. `null` for a count that began when the workflow was set. |
| `lines[].open_since` | When the round under way began: work was handed for review and its answer has not come. `null` between rounds. |
| `lines[].stopped` | `null`, or why nothing more is handed on for review along the line: `rounds` (the rounds have their answers) or `minutes` (a round ran over; it stays so when the answer comes). |
| `lines[].verdict` | `null`, or the answer that ended the last round: `{at, by, message, text}`. `text` is the first 240 characters of that message as the station stores it (`null` when it is no longer kept). **It is an agent's words: data, shown as text.** |

### `workflow.set {project, workflow, expected?}`

**0.4.41.** If supplied, `expected` is the workflow last read or `null`
for an empty workflow. The station checks it while holding the project file
writer lock. A conflicting update returns `invalid` and preserves the file.
An identical save is still a no-op. Omitting the field retains the older
unconditional behavior. Zero rounds or minutes and a second review line
between the same pair in either direction are rejected.

The deck saves named templates in local browser storage. They use positions
in the displayed agent list and omit the check text. Applying one changes the
draft. Only an explicit save updates the station.

`workflow` is the record, or `null` to take the workflow away. Leaving it out is `invalid`, so
that a call that forgot it removes nothing.

```json
{"station": "studio", "project": "demo", "changed": true,
 "workflow": {"…the record as saved…"}, "told": ["codex", "dev"]}
```

The record is checked, then written to the project's file by the road a layout is saved
(written beside the file and moved into place). `invalid`, with which, for a shape or a kind
nobody knows, a name that is no name, a line from a pane to itself, more than 64 lines, or a
check that is too long or more than one line; nothing is written then.

`{changed: false, told: []}` when the file already has exactly this record: nothing is written,
nobody is told and no count is changed. Otherwise `told` names the agents that were sent the
note below, and **every count of the project begins again** (`live.since` is now): the counts
are of the workflow as the owner set it. This is the only way a number of the record changes,
and the call is the owner's alone.

### `workflow.allow {project, from, to, rounds}`

The owner allows a review line more rounds in the count it is in (the owner's decision, 17 Dec
2026: an owner-only "allow N more rounds"). `from` and `to` name a `review` line of the
project's workflow; `rounds` is a number from 1 to 20, and 1 when it is left out.

```json
{"station": "studio", "project": "demo", "from": "dev", "to": "codex", "rounds": 2,
 "live": {"…as in workflow.get…"}}
```

- Exactly `rounds` further rounds may begin, on top of what is left of the workflow's own
  number; where more rounds were begun than allowed (a task's result is counted and never
  refused), on top of those.
- A stop is cleared. A round under way that ran over its minutes has them again from now; one
  that was answered late is only let go.
- The record and the project's file are not changed. What is allowed is of this count: it is
  gone when the count starts again (a new job, or a changed `workflow.set`).
- The owner is told again if the line comes to a limit again.
- `invalid` for a number that is not 1 to 20, a line that is not a review line of the workflow,
  and a workflow whose rounds are not counted. `denied` to everyone but the owner.
- Done once by the request's id: a second try of the same request adds nothing more.

## What agents are told

After a change, each agent pane of the project that is running is sent **one** note from the
owner, by the road every message takes. It is made from the record: the lines that name that
pane (what it sends first, then what it is sent), whether the lines are held to, the writer, the
rounds and the minutes. For the record above, to `dev` (whose role is `builder`):

> From the owner: how this project works from now on. You (dev, builder) hand work to codex for
> review; codex answers with a verdict. plan hands work to you. A message to another agent of
> this project is delivered only along these lines; you can always write to the owner (`you`).
> You are the one pane that edits the code. At most 3 review rounds for a job, counted by the
> station: a round is work handed for review and the answer to it. After that the station hands
> on no more for review until the owner gives a new job or allows more rounds.

- It is under 1,200 characters whatever the record holds: lines that do not fit are counted
  ("4 more lines of the workflow name you: ask the owner.").
- A role is said only when it is a role's name. The check's text is never said; that there is
  one is ("The owner has recorded a check that work is meant to pass before it is handed on; ask
  the owner for it.").
- The minutes, where they are counted: "At most 20 minutes a round: when the answer takes
  longer the owner is told, and no further round begins until the owner gives a new job or
  allows more rounds."
  Where the rounds and the minutes are not counted (no `review` line, or lines not held to),
  only the numbers are said: "At most 3 review rounds. At most 20 minutes a round."
- For a `free` workflow, or one with no line: "Any agent of this project may hand work to any
  other: no line is held to."
- When the workflow is taken away: "From the owner: this project has no workflow from now on.
  What you were told about who hands work to whom no longer holds: any agent of this project may
  hand work to any other."
- **0.4.41.** A project start digest also includes the enforced workflow.
  This covers agents that receive the digest at startup, restart or compaction.
  Hooks that never request context still learn the rule on refusal.

## What is enforced

An agent's `send` or `reply` (`msg.send`, `msg.reply`) to another agent pane of **its own
project, on this station**, where the project's workflow is not `free` and has at least one line:
delivered when a line allows that direction (`hand`: from `from` to `to`; `both` and `review`:
both ways), refused otherwise with `denied`:

> the owner's workflow for demo has no line from dev to plan: you may hand work to codex. Ask the
> owner (send to `you`) if this is wrong.

("no other agent" where no line lets it send to anyone.) A refused message is not stored.

Never refused:

- anything the owner sends, to anyone;
- an agent writing to `you`;
- a message to or from a pane that runs no agent (a shell);
- a message to a pane of another project or of another station (links and routes decide those,
  as before);
- the result of a task: `task_result`, and a `reply` to a message of kind `task` by the pane it
  was sent to. Whoever gave the work is owed its result;
- a helper started by `delegate` and the pane that started it, in both directions. `delegate`
  itself is never refused: it starts a new pane and writes to none. A helper is on no line, so
  it reaches no other agent of the project.

With no workflow, a `free` one, or one with no line, nothing is refused.

### The rounds and the minutes of a review line

Where the lines are held to and the workflow has a `review` line (`counted`), the station counts
along each such line, for each job (below):

- **A round begins** when the line's `from` sends its `to` a message and no round is under way.
  What `from` sends before the answer is the same round.
- **A round ends** with the next message from `to` to `from`. That message is taken as the
  verdict. A message from `to` with no round under way ends nothing.
- The station does not read what is written: a question from the reviewer ends a round like any
  answer, and the reply to it begins the next.
- **A round's minutes** run from the message that began it to its answer.

**At a limit** (the rounds the record allows have their answers; or a round has waited longer
than the record's minutes, which is looked for every three seconds) the line is stopped: a
message from its `from` to its `to` is refused with `denied` and not stored.

> the owner's workflow for demo allows 3 review rounds between dev and codex for a job, and
> they are done: the station hands nothing more to codex for review until the owner gives dev a
> new job or allows more rounds. The owner has been told; say where the work stands (send to
> `you`).

> review round 2 between dev and codex ran over the 20 minutes the owner's workflow for demo
> allows: the station hands nothing more to codex for review until the owner gives dev a new
> job or allows more rounds. The owner has been told; say where the work stands (send to
> `you`).

(Where the owner allowed more: "… allows 3 review rounds between dev and codex for a job, the
owner allowed 2 more, and they are done: …".)

The owner is told once each time a line comes to a limit, in a notice of the kind `needs_you`
("demo: dev and codex have used their review rounds", "demo: a review round ran over its
minutes"), which says the two ways on. A notice carries no action: more rounds are allowed on
the deck's strip, or with `workflow.allow`.

Delivered at a limit as before: the answer from `to` to `from` (a round that ran over gets its
verdict, and the line stays stopped); everything in "Never refused" above; and every other
line. The result of a task that goes from `from` to `to` is delivered and counted, so `round`
can pass `rounds`.

**A count is a job's** (the owner's decision, 17 Dec 2026). A review line's count starts again
with each new job given to its `from`, the agent whose work is reviewed:

- a message the owner writes to that agent (`msg.send` or `msg.reply` called as the owner), of
  any kind;
- a message of the kind `task` to that agent from another agent that is a pane of the same
  project, is no helper, and is none of that agent's reviewers (a lead handing out work).

Starting again clears a stop, puts the round back to none (a round under way is let go: its
answer, when it comes, ends no round of the new job), and lets go of the last verdict and of
what the owner allowed on top. It is written to the ship's log (`workflow.again`).

**What does not start it again:** anything the reviewer sends, a note or a task; a task from
any of the agent's reviewers; a task from a helper; a note from another agent; the result of a
task; what the station writes in the owner's name (a role given, a workflow set, a review
loop's findings); what the owner writes to another agent; a message that arrives from another
station by the relay; and what the owner types into the agent's own pane, which is no message
(`DECISIONS.md` has that as open). So neither end of a review line starts its own count again.

**Who changes what.** The owner allows a line more rounds with `workflow.allow`. The owner's
`workflow.set` with a record that differs from the one in the file changes the numbers and
starts every count again. No agent, read-only caller or station has a call that sets anything
of a workflow or allows a round. The count and what was allowed are kept in the station's
database (its key/value table, `workflow.live:<project>`), so a restart or an upgrade changes
nothing of them.

## What is not enforced, and not built

- The writer: any pane can still edit the code.
- The rounds and the minutes where there is no `review` line, or the lines are not held to:
  told, and not counted. (A recipe's own limits, `[review]` in the project's file, are apart
  and unchanged.)
- The record is a file of the repository: an agent that edits `.spandeck/project.toml` changes
  a number, as it could add a line. The count is not in that file.
- At a limit nothing but the next hand-over is refused: no agent is stopped or told at that
  moment, and no task is failed.
- An agent that is no reviewer and has a line to the reviewed agent starts its count again by
  sending it a task: that is the rule, and the ship's log says who gave each job.
- The check: never run.
- Stages: the station knows a review line's round and whether its answer is owed, and nothing
  more of where a job stands. It knows one job from the next only by a new one being given
  (above).
- A command line; a call by which an agent reads the workflow.
- A line with `you` at an end is recorded and told, and changes nothing: the owner is never
  held to a line, and every agent can always write to the owner.
