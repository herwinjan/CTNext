# CTnext plug-ins

A plug-in adds actions to CTnext: for a device in your home, a program, a web service.
In CTnext you choose **Plug-in** as the action of a key, button or knob, and then the plug-in's action.

These come with CTnext and are good examples:
- `bang-olufsen/`: B&O devices in the home network (found with Bonjour, no login).
- `home-assistant/`: one or more Home Assistant servers, with an access token (connections).
- `music-assistant/`: one or more Music Assistant servers; covers as pictures over a block of keys.
- `ai-agents/`: a signal when an AI coding agent (Claude Code, Codex) is done or waits for you. It uses
  no network: the agents leave their signals as small files in its data folder. It shows the two
  permissions `buzz` and `background`.
- `obs/`: one or more OBS Studio's, through its WebSocket server (obs-websocket 5) with a password;
  recording, streaming and scenes on keys.

`../plugin-kit/` has the parts they share: talking with CTnext, a small HTTP client, Bonjour, and making
pictures (JPEG or PNG) into what CTnext takes.

## What a plug-in is

A folder with two things in it:

```
my-plugin/
  plugin.json   what it is, what it may do, its actions
  my-plugin     its program (a native macOS executable)
```

Users add a plug-in with **CTnext → Plug-ins… → Add a plug-in…**. CTnext copies the folder to
`~/Library/Application Support/CTnext/plugins/<id>/`.

## How it is kept safe

- **Allowed first.** A plug-in the user added only runs after they saw what it may do and chose *Allow*.
  - CTnext first copies the folder to a place of its own. What the user sees and allows is read from that
    copy, and exactly that copy is installed.
  - CTnext remembers a fingerprint (SHA-256) of all its files. If any file changes, the user is asked again.
    A running plug-in whose files change is stopped.
  - A plug-in folder may only hold plain files and folders: at most 2,000 files, 300 MB, 6 levels deep.
    Links and special files are not allowed. A folder over these limits is refused as a whole.
- **Its own sandbox.** CTnext starts the program inside a macOS sandbox (`sandbox-exec`, deny by default).
  The plug-in **can**:
  - read its own folder;
  - read and write its data folder, `~/Library/Application Support/CTnext/plugin-data/<id>/`. This is its
    `HOME`, `TMPDIR` and working directory.
  - use the network, but only if it asks for the `network` permission;
  - give the console a short buzz, but only if it asks for the `buzz` permission (at most one every
    2 seconds; the user can switch it off per plug-in);
  - keep running while none of its keys is in view, but only if it asks for the `background`
    permission, and only while one of the user's profiles uses it.

  It **cannot**:
  - read any other file;
  - start other programs (scripts don't work either: write a native program);
  - press keys or move the mouse;
  - control other apps;
  - listen on the network.

  macOS can't limit a sandboxed program to the home network, so `network` also allows the internet.
  CTnext tells the user this.
- **Limited conversation.**
  - Messages are one line each, up to 512 KB.
  - Up to 100 messages a second are taken. A plug-in that floods CTnext is stopped.
  - While a plug-in starts, up to 32 actions and questions wait for it; more are skipped (CTnext logs it).
  - The other way, at most 256 messages wait for the plug-in to read them. When that queue is full, new
    actions are skipped (CTnext logs it). A plug-in that leaves it full for 5 seconds is stopped.
  - Shown texts are cut to 60 characters, list labels to 120.
  - A plug-in can only answer: show something on its own keys, give a list, report a problem. It can't
    change settings or start CTnext actions.
- **Started when needed, stopped when not.** CTnext starts a plug-in when one of its actions is used,
  when one of its values is on the console, or when the editor needs one of its lists. It stops the
  plug-in after 5 idle minutes.

  If the program stops by itself, CTnext starts it again, waiting a bit longer each time. After 5 stops
  in 5 minutes it stays off until the user chooses *Restart*.

## plugin.json

```json
{
  "id": "my-plugin",
  "name": "My plug-in",
  "version": "1.0.0",
  "author": "You",
  "description": "What it does, in one or two sentences.",
  "program": "my-plugin",
  "protocol": 1,
  "permissions": ["network"],
  "page_settings": [
    { "id": "device", "name": "Device", "choices": "devices" }
  ],
  "actions": [
    { "id": "volume", "name": "Volume up/down", "shows": true,
      "description": "Shown under the action in the editor.",
      "params": [ { "id": "step", "name": "Step", "type": "number", "min": -10, "max": 10, "default": "1" } ] },
    { "id": "source", "name": "Source",
      "params": [ { "id": "source", "name": "Source", "type": "choice", "choices": "sources" } ] },
    { "id": "mode", "name": "Mode",
      "params": [ { "id": "mode", "name": "What", "type": "choice", "default": "toggle",
        "options": [ { "value": "toggle", "label": "On/off" }, { "value": "on", "label": "On" } ] } ] }
  ],
  "translations": { "nl": { "Volume up/down": "Volume hoger/lager" } }
}
```

### Fields

**Basics**
- `id`: letters, digits, `-` and `_`, at most 40 characters. It is the name of the folder.
- `program`: a plain file name in the plug-in's folder.
- `protocol`: `1`.

**`permissions`**
- Empty: no network at all.
- `"network"`: the plug-in may use the network.
- `"buzz"`: it may send `buzz` (see the conversation).
- `"background"`: it is not stopped while a profile uses it, so it can notice something (and buzz)
  while another page is shown.

**`pauses`**: `true` when the plug-in takes part in CTnext's "Pause and resume" (a media
button that pauses what plays and, pressed again, plays exactly that again). It then gets
`hush` messages (see the conversation).

**`params`** (of an action)

| `type` | What it is | Options |
|---|---|---|
| `choice` | A list | Fixed: `options` with `value` and `label`. From the plug-in: `choices`, the name of a list it gives when asked. |
| `number` | A whole number | `min`, `max`, `default` |
| `text` | Free text | `default` |

All values reach the plug-in as strings.

A list for an action's setting (`choices`) gets, in its `context`, the settings above it too: the
attributes of the item chosen in the setting before it, for example.

**`page_settings`**
- Settings per page, such as which device the page's buttons are for.
- The user also sets a default for all pages in the Plug-ins window.
- An action can override one in its own settings, under the same `id`.

**`connections`** (optional)
- Servers or accounts the plug-in talks to, such as a Home Assistant server with its address and token.
  The user can add several, in the Plug-ins window, and chooses one as the default.
- `name`: what one is called ("Server"). `fields`: like `params`, with one more type, `secret`.
- A `secret` field (a token, a password) is kept in the macOS keychain, never in CTnext's settings file.
  It is only allowed here.
- A `text` field with `choices` gets a "Found" menu next to it, filled with that list from the plug-in
  (for servers it finds on the network).

```json
"connections": {
  "name": "Server",
  "fields": [
    { "id": "address", "name": "Address", "type": "text", "choices": "servers" },
    { "id": "token", "name": "Access token", "type": "secret" }
  ]
}
```

- To let a page or an action choose another connection than the default, give it a setting with
  `"choices": "@connections"` and the id `connection`. CTnext fills that list itself.

**`shows`**
- The action shows something on its key, or under its knob: a value, or on/off.
- With `"shows_only": true` it only shows: a press does nothing, and no `run` is sent for it
  (a sensor's value, say).

**`translations`**
- Texts by language code. Keys are the English texts of the manifest: names, descriptions and option
  labels.

## The conversation

The program reads from **stdin** and writes to **stdout**, one JSON object per line. Anything it writes
to **stderr** goes to the plug-in's messages in the Plug-ins window, so it is fine for debug output.

### CTnext → plug-in

| type | fields | meaning |
|---|---|---|
| `hello` | `protocol`, `language` (`"nl"`, `"en"`…), `ctnext` (version) | first message after the start |
| `run` | `action`, `params`, `context` | do an action (a press, or one step of a knob) |
| `choices` | `id` (number), `list`, `context` | give the list named `list` |
| `watch` | `items`: `[{id, action, params, context}]` | the shown actions now on the console (all of them, each time) |
| `connections` | `items`: `[{id, name, values}]` | all its connections, with every field (also the secrets). Comes after `hello` and again whenever they change. |
| `hush` | `on`, `context`, `others` | only with `"pauses": true`: `true`, pause what plays on the device of `context` (the page's, as for an action there) and remember it; `false`, play again what you paused (and forget it). `others`: the ids of the other plug-ins taking part, so you can leave them what they send (B&O leaves an AirPlay stream to Music Assistant). A plug-in holding what it paused is not stopped until the `false`. |
| `stop` | | end now (closing stdin means the same) |

`context` holds the settings that apply: the page's own settings on top of the defaults,
e.g. `{"device": "12345678"}`. With connections, it also has `connection`: the id of the one to use (the
action's own choice, else the page's, else the default).

### Plug-in → CTnext

| type | fields | meaning |
|---|---|---|
| `ready` | | started |
| `face` | `id` (from `watch`), `text`, `on` (bool), `level` (0–1), `tone`, `history`, or `problem` | what a key shows. `text` goes under the key's name; a `text` that starts with a number (`"118 W"`, `"17,5 °C"`) is kept for the key's graph. `history` (optional, once): what that number was before, as `[[unix seconds, number], …]`, oldest first, at most 3000 and a day back; CTnext fills the key's graph with it instead of starting it from now. `on: false` dims the key. `level` draws a bar. `tone` (`"good"`, `"alert"` or `"busy"`) says what the state means: the key takes CTnext's colour for it (green, red, blue) instead of its own; leave it out for the key's own colour. `problem` (a reason, such as "Device not found"): it can't reach what it shows; the key gets a sign, and the reason shows in the Inspector. |
| `image` | `id` (from `watch`), `png` (base64), or no `png` to take it away | a picture on a key or block, such as an album cover |
| `choices` | `id` (from the request), `items`: `[{value, label}]`, or `error` | the answer to `choices` |
| `log` | `text` | a line in the plug-in's messages |
| `status` | `connection` (its id), `ok` (bool), `text` | how a connection is doing ("412 items", "Wrong token"), shown in the Plug-ins window |
| `error` | `text` | a problem; it also goes in CTnext's log |
| `buzz` | | a short buzz of the console, as a signal (needs the `buzz` permission; one sooner than 2 seconds after the last is left out) |

### Writing the program

- **Don't block reading stdin.** Do slow work (network, waiting) on other threads.
- **Send faces only when they change.**
- **Pictures are PNG only**, at most 1024 × 1024 pixels and 10 a second. Decode other formats (JPEG)
  in the plug-in, inside its sandbox: CTnext itself only reads PNG, with a memory-safe decoder.
  Send a picture only when it changes, apart from the face: a face can change every second (a song's
  time), the cover only with the song. A key can cover a block of keys (the user chooses up to 4 × 3);
  a picture of about 270 × 270 suits a 3 × 3 block.
- **Coalesce knob turns.** A fast turn sends many `run` messages; combine the ones that queue up
  (the B&O plug-in adds up volume steps).
- **Expect `watch` often.** It comes again with every page change. Forget faces of ids that are no longer
  in it.
- **Ids are not positions.** An item gets a new `id` whenever what it shows changes (another action, other
  settings, another page). Faces for an old id are ignored, so a late answer can't land on the wrong key.
- **Keep actions in order.** Handle `run` messages in the order they come, also when finding the device
  takes a moment.

### Trying it out

A plug-in is just a program with stdin and stdout, so you can try it in Terminal:

```sh
printf '%s\n' '{"type":"hello","language":"en"}' '{"type":"choices","id":1,"list":"devices"}' | ./my-plugin
```
