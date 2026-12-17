# The workflow API

The station side of a project's workflow (`DECISIONS.md`, "A project's workflow: the record and
who may hand work to whom"). The owner, 17 Dec 2026: "I should be able to set a role and workflow
on how they should communicate". The code is `crates/core/src/workflow.rs` (the record, its
checks, what agents are told, the calls) and one question asked in `crates/core/src/messages.rs`
(may this agent write to that one). The deck's diagram is not built yet: this is what it will
call.

## The model in six lines

- **A workflow** says, for one project, which agent pane hands work to which, who the one writer
  is, and a few limits. It is set by the owner, from a diagram.
- **It is a table of the project's file** (`[workflow]` in `.spandeck/project.toml`), so it
  travels with the repository as the panes and layouts do. A file without one behaves as before
  there was one.
- **One thing is held to by the station: the lines.** Where a workflow's shape is not `free` and
  it has at least one line, an agent's message to another agent of the same project is delivered
  only along a line.
- **The rest is recorded and told**: the writer, the rounds, the minutes. Nothing on the station
  acts on them yet. The check is recorded and never run.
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
| `rounds` | Optional number. Review rounds at most. Recorded and told. |
| `minutes` | Optional number. Minutes a round at most. Recorded and told. |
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

- **`workflow.set` is the owner's only**: refused (`denied`) to an agent (a pane's token), to the
  read-only caller and to a station acting for itself. `workflow.get` is for the owner and the
  read-only caller, and refused to an agent and to a station acting for itself.
- **Another station is reached as everywhere**: `peer.call {station, method, params}`, the
  owner's request passed on. The calls go to the station the project is on.
- **Is the station new enough?** `station.info` has `"workflow"` in `caps`. A station without it
  knows neither call and holds nobody to a line.
- **Text is data** for whoever shows it: names, roles and the check are shown as text, never as
  HTML.
- **Errors** are `{code, message}`; `message` is a sentence for the owner.

## Events

`project.updated` (with the project) when a workflow is set, changed or taken away: the event a
saved layout gives. Ask `workflow.get` again.

In the ship's log: `project.workflow` (`{saved, shape, lines}` or `{removed}`) and
`workflow.refused` (`{from, to}` with the pane: who was refused writing to whom, never what was
written).

## The calls

### `workflow.get {project}`

```json
{"station": "spark2", "project": "demo", "enforced": true,
 "workflow": {"shape": "pair", "writer": "dev", "rounds": 3,
              "line": [{"from": "dev", "to": "codex", "kind": "review"}]},
 "panes": [{"name": "codex", "role": "critic", "pane": "p01…", "running": true, "helper": false},
           {"name": "dev", "role": "builder", "pane": "p02…", "running": true, "helper": false},
           {"name": "plan", "role": null, "pane": null, "running": false, "helper": false}]}
```

`workflow` is `null` when the project has none. `enforced` says whether its lines are held to
(a shape other than `free`, and at least one line). `panes`: the project's agent panes that are
running, by name, then the agent panes its file defines that are not started (`running: false`,
`pane: null`). `helper` is true for a pane `delegate` started. A pane that runs no agent is not
listed. `not_found` for a project this station does not have.

### `workflow.set {project, workflow}`

`workflow` is the record, or `null` to take the workflow away. Leaving it out is `invalid`, so
that a call that forgot it removes nothing.

```json
{"station": "spark2", "project": "demo", "changed": true,
 "workflow": {"…the record as saved…"}, "told": ["codex", "dev"]}
```

The record is checked, then written to the project's file by the road a layout is saved
(written beside the file and moved into place). `invalid`, with which, for a shape or a kind
nobody knows, a name that is no name, a line from a pane to itself, more than 64 lines, or a
check that is too long or more than one line; nothing is written then.

`{changed: false, told: []}` when the file already has exactly this record: nothing is written
and nobody is told. Otherwise `told` names the agents that were sent the note below.

## What agents are told

After a change, each agent pane of the project that is running is sent **one** note from the
owner, by the road every message takes. It is made from the record: the lines that name that
pane (what it sends first, then what it is sent), whether the lines are held to, the writer, the
rounds and the minutes. For the record above, to `dev` (whose role is `builder`):

> From the owner: how this project works from now on. You (dev, builder) hand work to codex for
> review; codex answers with a verdict. plan hands work to you. A message to another agent of
> this project is delivered only along these lines; you can always write to the owner (`you`).
> You are the one pane that edits the code. At most 3 review rounds.

- It is under 1,200 characters whatever the record holds: lines that do not fit are counted
  ("4 more lines of the workflow name you: ask the owner.").
- A role is said only when it is a role's name. The check's text is never said; that there is
  one is ("The owner has recorded a check that work is meant to pass before it is handed on; ask
  the owner for it.").
- For a `free` workflow, or one with no line: "Any agent of this project may hand work to any
  other: no line is held to."
- When the workflow is taken away: "From the owner: this project has no workflow from now on.
  What you were told about who hands work to whom no longer holds: any agent of this project may
  hand work to any other."
- **Not told:** a pane started after the workflow was set, and an agent that shortened its
  conversation since. Either learns of a line it has not got when a message is refused.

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

## What is not enforced, and not built

- The writer: any pane can still edit the code.
- The rounds and the minutes: nothing counts them. (A recipe's own limits, `[review]` in the
  project's file, are apart and unchanged.)
- The check: never run.
- Stages and verdicts: the station does not know where a piece of work stands or whether a
  verdict is owed.
- The deck's diagram; a command line; a call by which an agent reads the workflow.
- A line with `you` at an end is recorded and told, and changes nothing: the owner is never
  held to a line, and every agent can always write to the owner.
