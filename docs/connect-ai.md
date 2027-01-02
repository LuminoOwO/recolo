# Connecting Claude (or another AI) to Recolo

## The short version

Recolo comes with a small helper program called **`recolo-mcp`**. AI apps like
Claude Code and Claude Desktop can start it in the background and ask it things
like "what's on my board?" or "pin this link". It speaks **MCP** (the Model Context
Protocol), a common language AI apps use to talk to tools on your computer.

It all happens on your computer: the AI app starts `recolo-mcp`, and that reads
and writes the same board files the Recolo app uses. Nothing gets uploaded
anywhere by Recolo itself. (What you show the AI does go to the AI service,
like everything else you tell it.)

**You decide what the AI can see.** No board is shared until you switch it on, and
you can protect single pins or whole folders.

So there are three steps:

1. Install Recolo (that installs `recolo-mcp` too).
2. Tell your AI app about `recolo-mcp` (one command or one config file).
3. In Recolo, share the boards the AI may use.

---

> **Using claude.ai or the Claude phone app?** Those can't start programs on your computer.
> If your boards are on your own server (`recolo-server`, see [server.md](server.md)), add it
> as a connector instead: [claude.ai connector](#claudeai-and-the-claude-apps-connector) below.

## 1. Install Recolo

- **Linux (.deb):** `sudo dpkg -i recolo_<version>_amd64.deb`. That puts
  `recolo-mcp` in `/usr/bin`.
- **Linux (tarball):** unpack it and run `./install.sh`. That puts it in
  `~/.local/bin/recolo-mcp`.
- **Windows:** besides the installer there is a `recolo-cli-<version>-windows-x64.zip`
  with `recolo.exe` and `recolo-mcp.exe`. Unpack it somewhere permanent, e.g.
  `C:\Users\<you>\recolo-cli\`.

Check that it's there: in a terminal, `recolo-mcp --help` should print a short
help text (on Windows use the full path to `recolo-mcp.exe`).

## 2. Tell your AI app about it

### Claude Code (terminal)

```sh
claude mcp add --scope user recolo -- recolo-mcp
```

`--scope user` makes it available in every folder you use Claude Code in (without
it, it only works in the current project). Check it with:

```sh
claude mcp list
```

It should show `recolo: recolo-mcp - ✔ Connected`. Inside a Claude Code session,
`/mcp` shows it as well.

If `recolo-mcp` isn't on your `PATH`, give the full path instead, e.g.
`claude mcp add --scope user recolo -- /usr/bin/recolo-mcp`.

### Claude Desktop (Windows, macOS)

Open Claude Desktop → **Settings → Developer → Edit Config**. That opens
`claude_desktop_config.json`. Add Recolo to it:

```json
{
  "mcpServers": {
    "recolo": { "command": "C:\\Users\\<you>\\recolo-cli\\recolo-mcp.exe" }
  }
}
```

(On macOS use the path where `recolo-mcp` lives instead.) If the file already has
other servers, add the `"recolo": { … }` entry next to them inside `"mcpServers"`.
Then quit Claude Desktop completely and start it again. Recolo's tools show up
under the tools / connectors button in the chat box.

### Other AI apps

Any app that supports **local (stdio) MCP servers** works the same way: the command
to start is `recolo-mcp`, with no arguments. If your boards live in a special place,
you can pass `RECOLO_DIR=/path/to/boards` as an environment variable, but normally
it isn't needed: `recolo-mcp` uses the folder chosen in Recolo's
**Settings → Board folder**.

> Recolo currently works with AI apps running **on your computer**. claude.ai in the
> web browser can't start programs on your computer, so it can't use `recolo-mcp` yet.

### claude.ai and the Claude apps (connector)

With your boards on `recolo-server`, Claude on the web, on your phone and in Claude Desktop
can reach them like the GitHub connector, without anything running on your computer:

1. Open **<https://claude.ai/customize/connectors>** (in Claude Desktop and the apps it's
   **Customize → Connectors**; it's not under Settings) → **+ Add** → **Add custom connector**.
2. URL: your server's address plus `/mcp`, for example `https://recolo.example.com/mcp`
   (the web page's ⚙ Settings shows yours) → **Continue**. Check the name (`Recolo`).
3. Sign-in method: **OAuth** → **Automatic registration (DCR)** (not "Claude's OAuth client
   (CIMD)", which Recolo doesn't offer; no client ID or secret needed) → **Add**.
   *Or* **API key** with a device token made for Claude (`recolo-server token add "claude"`),
   sent as **Authorization: Bearer**: simpler, but that token could also use the sync API
   (all boards, including unshared ones), while the OAuth token only works for `/mcp`.
4. **Connect.** A Recolo page opens: paste one of your device tokens (or nothing, if that
   browser is logged in to the Recolo web page) and click **Allow**.
   A token just for this is tidy: `recolo-server token add "claude"`.
5. In a chat: **+** (lower left) → **Connectors** → switch Recolo on, and ask away.

The server must be reachable from the internet over HTTPS on the normal port 443 (claude.ai
connects from Anthropic's servers, and doesn't accept addresses with another port).

**"Couldn't register with Recolo's sign-in service"?** Then claude.ai's requests most likely
never reached Recolo. Check with `recolo-server` logs (`podman logs recolo | grep connector`
shows every OAuth and `/mcp` request): no `POST /oauth/register` line means something in front
of it blocked them. Usual suspects behind Cloudflare: a **geoblock** (Anthropic's servers are in
the US): add `and http.host ne "recolo.example.com"` to that rule; **Browser Integrity Check**
or bot rules; AI crawler blocking. Exempting just the Recolo hostname is safe, every request
needs a token anyway.

**A new tool doesn't show up after an update of the server?** AI apps remember the list of tools: start a new chat, or
disconnect and connect Recolo again in the connector's settings.

The same sharing rules apply as below: only shared boards, read-only and hidden pins stay
that way, new pins wait in the From Claude tray. Pictures can only be pinned by their web
address there (the server never reads files from its own disk for the AI).

On the server, `recolo-server ai list` shows connected AI apps and
`recolo-server ai rm <id>` (or `all`) disconnects them.

Other MCP clients that support remote servers with OAuth work the same way. Clients that only
take a fixed header can use a device token: `Authorization: Bearer pb_…` with the same URL, e.g.
`claude mcp add --transport http recolo https://recolo.example.com/mcp --header "Authorization: Bearer pb_…"`.

## 3. Choose what the AI may see

Out of the box the AI sees **nothing**. In Recolo:

- **Share a board:** open the **Boards** panel and tick **AI** next to the board. Untick it
  to stop sharing.
- **Protect a pin or folder** on a shared board: right-click it → **AI access**:
  - **AI can read and change it**: the normal setting.
  - **AI can only read it**: the AI can look, but not edit, move, remove or tie strings
    to it. Shows a small lock.
  - **Hidden from AI**: the AI can't see or find it at all, and strings to it aren't
    shown either. Shows a crossed-out eye.

  A folder's setting covers everything inside it.

The same from a terminal: `recolo board share "My board" on` and
`recolo edit "Tax papers" --ai hidden` (or `read-only`, `open`). `recolo boards` and `recolo ls`
show what is shared and protected.

The AI can't change any of these settings itself. One exception for convenience: a
board the AI **creates** is shared from the start (you can switch it off).

## Things to try

Once it's connected and a board is shared, just ask in plain words:

- "What's on my *Project ideas* board?"
- "Pin this link to my Homelab board: https://wiki.archlinux.org/title/Wake-on-LAN"
- "Make a folder *Car* around the pins about the car and connect it to *Budget*."
- "Search my boards for anything about batteries."
- "Make a new board *Trip planning* with a checklist note for packing."

New pins from the AI wait in the board's **From Claude** tray (the orange button at the
top) until you place them, so it never messes up your layout. Changes appear in the
app right away; every change you make in the app can be undone with Ctrl+Z.

## If it doesn't work

| What you see | What to do |
|---|---|
| `claude mcp list` says *Failed to connect* | Run `recolo-mcp --help` in a terminal. If that fails, use the full path to it in the `claude mcp add` command. |
| The AI says no boards are shared | Click **AI** next to the board name in Recolo. |
| The AI says *read-only* or can't find a pin | It's protected or hidden: right-click it in Recolo → **AI access**. |
| The AI sees other boards than the app | The app and the AI use different board folders: compare **Settings → Board folder** with `recolo path`, and check whether `RECOLO_DIR` is set somewhere. |
| Claude Desktop shows no Recolo tools | Check the JSON (commas, `\\` in Windows paths), then quit Claude Desktop completely and restart it. |
