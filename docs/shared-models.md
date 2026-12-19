# Shared OpenCode models

Use Spandeck 0.4.43 or later on the serving station and each
station that runs OpenCode. Keep the usual loopback listener for the deck.
The browser can be on any device.

## Set up a private model server

1. On the machine serving the model, put `opencode-share.json` beside
   Spandeck's `config.toml`. Use the port of the local OpenAI-compatible
   server and its real model IDs. For example, this grants access to one model.

   ```json
   {"providers":{"ssd":{"port":18004,"models":["example-vision"]}}}
   ```

2. On **one** station, put `opencode-import.json`
   in Spandeck's config directory. Replace `studio` with the serving
   station's Spandeck name. Use limits the model actually supports.

   ```json
   {
     "station": "studio",
     "default": "ssd/vision",
     "providers": {
       "ssd": {
         "name": "Internal SSD",
         "models": {
           "vision": {
             "id": "example-vision",
             "name": "Vision",
             "modalities": {"input": ["text", "image"], "output": ["text"]},
             "tool_call": true,
             "limit": {"context": 131072, "input": 98304, "output": 32768},
             "options": {"reasoningEffort": "low"},
             "variants": {"high": {"reasoningEffort": "high"}}
           }
         }
       }
     }
   }
   ```

3. Start or restart that station. A successful import replaces the saved
   catalog and its suggested default. It preserves explicit model choices,
   skills and other agent settings. It saves `agent-setup.json` and removes the import file. The normal Agent
   setup sync distributes the catalog. Check the station log if the import
   file remains. To revise the catalog, repeat with the full updated list.
4. In **Agent setup**, choose the OpenCode model and **Save for every station**.
   The default option follows the imported preference. A pane's **Model**
   button applies to that pane alone. Existing processes keep their startup
   settings. Start a fresh pane to pick up a new catalog. If a saved choice
   no longer exists, launching the pane stops with a message. Choose a
   listed model or reset the choice to the catalog default.

The catalog syncs independently of the rest of Agent setup. Older stations
can still exchange ordinary settings. After upgrading, connect to any
updated station with the catalog to catch up, even if the other settings
already match. A station that has synced can start offline with its local copy.

To clear the catalog, choose **Remove saved models** and **Save for every
station**. This also clears a default pointing to a removed shared model.
Use **Cancel** to discard the pending removal. Remove the local grant on
the serving machine to revoke access there. Deleting a catalog leaves the
model files and local grants alone.

## Check the connection

Open **Agent setup** or run `spandeck models`. The saved entries include the
station and the result of checking its local grant and `GET /v1/models`.
The JSON output includes both configured limits and the server context
when reported. Reopen the panel or repeat the command for a fresh check.

- **Available** means the server lists the approved ID. A request may still
  need to load the model.
- **Not shared** means the local grant is missing or does not cover this ID.
- **Model not listed** means the server answered but omitted the ID.
  Check that the correct store is mounted and configured.
- **Server unavailable** means the local listing failed. **Station offline**
  means Spandeck could not reach the host. **Status unknown** can also
  mean the serving station still needs an upgrade.
- **Saved context exceeds server limit** means the profile needs a lower
  limit. Correct the import and publish the whole catalog again.

**Test vision** sends four colored stripes to a saved image model. A pass
means the endpoint returned the colors in order. This can load the model.
It does not test a particular agent's choice to read a file or use OCR.

A station shown online can still have a stopped or unavailable model server.
The local server must accept requests to `/v1/chat/completions` on IPv4
loopback without an API key. Each provider can point to a different service.
Use separate provider names for different ports. Spandeck sends the selected
model ID and leaves storage, loading and eviction to the server. The profile
does not contain weights, credentials, plugins or executable instructions.

If the host is offline, the saved list remains available. Restore its
connection or choose another available model. Removing the local grant
stops new requests. The server can stay private to its own machine throughout.
