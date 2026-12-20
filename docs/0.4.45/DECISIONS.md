# Unreleased Spandeck decisions

## OpenCode model selection (20 Dec 2026, issue #11)

This revises the picker and pane startup decisions for OpenCode. A resumed
conversation can keep its own provider even after a change of startup model.
Chat shows the full station catalog, the saved provider/model ID and the
default for new panes. Matching by alias alone can select the wrong provider.

An explicit profile choice opens OpenCode's own picker in the same pane.
The station can type the listed display name only after recognizing the
empty model search and its shortcut row. Leave manual search available.
The owner confirms the provider and any variant. OpenCode saves the
selection on the next message. Spandeck leaves the conversation database
and fleet defaults untouched.
