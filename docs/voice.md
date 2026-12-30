# Voice notes, commands and assistants

Press `V` (or + → Voice note…), speak, and Recolo asks where it goes. Where speech can be turned into text (Android,
browsers with a speech service) it also understands commands. The computer apps have no speech recognition: they keep
the recording as a sound.

## What it understands

| Say | What happens |
|---|---|
| "Remind me tomorrow at 8 to water the plants" | A note with a reminder. Also "in 10 minutes", "on Friday at 6 pm", "every Monday at 7", "every day at 9", "tonight" |
| "Wake me at 6:30", "Set an alarm for 7" | An alarm clock |
| "Make a list of tent, torch and rope" | A checklist |
| "Add milk and eggs to shopping" | Into the note, folder or board of that name (this board first). In a note with checkboxes they become checkboxes |
| "Open holidays" | Opens the board, or goes to the folder or note |
| "Search for pancakes" | Searches all boards |
| anything else | A note |

The window shows what was understood, so a wrong day or word can be corrected before it's placed.

**Settings → Voice** (per device):

- **After speaking:** always ask, ask only when it isn't clear where it goes, or never ask (unclear ones wait in the tray).
- **Language**, and **the words for commands**: change them for another language or your own way of saying things. The
  names of days and "in 10 minutes" come from the chosen language by themselves.
- **Try it:** type a sentence and see what it would do.

## Android

- **Hold Recolo's icon → Voice note**, or add the **Voice note** tile to the quick settings. The board stays closed;
  Recolo asks where the note goes the next time you open it. Reminders, alarms, "open" and "search" open Recolo at once.
- **As the phone's assistant:** Android settings → Apps → Default apps → Digital assistant app → Recolo. Then the
  assistant gesture or button listens for Recolo. (It replaces the assistant you have now.)
- **Other assistants:** Recolo takes part in Android's "create a note" action, so assistants that let you choose a notes
  app can hand notes to it.

The listening is done by the phone's own speech app; Recolo needs no microphone permission.

## Claude

With the [connector](connect-ai.md), Claude can add to your boards in voice conversations too.

## Siri, Home Assistant and others: the server's note address

Anything that can send a web request can hand in a note to your own server. It waits in the board's tray.

Make a token that can do only this, so it's no harm if someone else sees it: Settings → Server → name, tick "It may only
hand in notes", Make a token. Or on the server:

```sh
recolo-server token add "Kitchen speaker" --notes-only
```

```sh
curl https://recolo.example.com/api/note -H "Authorization: Bearer pb_…" \
  -H "Content-Type: application/json" -d '{"text": "Buy milk", "board": "Shopping"}'
```

`text` or `title` is needed; without `board` it goes to the default board. A form with the same fields or plain text
works as well. The answer is `{"ok": true, "said": "Noted."}`. Commands aren't understood here: the text becomes a note
as it is.

**Siri (iPhone, iPad, Mac, Watch):** in Shortcuts make a new one with *Dictate Text*, then *Get Contents of URL*: your
address with `/api/note`, method POST, header `Authorization` = `Bearer pb_…`, request body JSON with `text` = Dictated
Text. Its name is what you say to Siri.

**Home Assistant:** in `configuration.yaml`, then use `rest_command.recolo_note` in an automation or a voice sentence:

```yaml
rest_command:
  recolo_note:
    url: https://recolo.example.com/api/note
    method: POST
    headers:
      Authorization: !secret recolo_token   # Bearer pb_…
    content_type: application/json
    payload: '{"text": {{ text | tojson }}, "board": "Shopping"}'
```
