# Spandeck 0.4.44 decisions

## Codex history and Chat (20 Dec 2026, issue #10)

This extends the 18 November decision on Codex history to cover the
owner’s message box. The original exception for owner drafts no longer applies.

- **Owner drafts (20 Dec 2026, #10).** Codex can append shortcuts and a warning count to its history keys and put a rule above the input box. Those keys mean navigation. While Codex is in history, keep the draft and ask the owner to return to the bottom before sending. Leave explicit terminal keystrokes and paste without Enter available. The screen is sampled before typing. A Codex in a turn is still told about mail by its hooks.
- **Chat (20 Dec 2026, #10).** A reopened prompt must draw its contents even if its choices are unchanged. Leave the raw session intact and omit a complete trailing Codex memory citation block from the displayed assistant reply and its expanded text. Preserve the owner's messages and quoted code.
