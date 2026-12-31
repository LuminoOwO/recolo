# Recolo on your own server

`recolo-server` keeps your boards on a computer that's always on (a home server, a small
VPS) and syncs them with your devices. It also serves the board as a web page, so any browser
can open it, with no app installed.

It runs in a container. These steps use **Podman** on Debian; Docker works the same way
(replace `podman` with `docker`).

> Status: the server, the web page, syncing the desktop and Android apps, and the claude.ai
> connector work (issue #12).

It listens on port 8787 inside the container. If that port is taken on your server, publish
another one, e.g. `-p 8790:8787` (`PublishPort=8790:8787` in the Quadlet file).

## 1. Get the image

**Pull it** (built and tested by GitHub Actions on every change to `main`, x86_64):

```sh
podman pull ghcr.io/luminoowo/recolo-server:latest
```

**Or build it on the server:**

```sh
git clone https://github.com/LuminoOwO/recolo && cd recolo
podman build -t recolo-server -f packaging/server/Containerfile .
```

## 2. Run it

```sh
podman run -d --name recolo --restart=always \
  -p 127.0.0.1:8787:8787 \
  -v recolo-data:/data \
  ghcr.io/luminoowo/recolo-server:latest
```

- Boards live in the volume `recolo-data` (`/data` inside: the same folder layout as on a
  desktop, one `board.json` per board).
- `127.0.0.1:8787` keeps it reachable only from the server itself; a tunnel or reverse proxy
  makes it public over HTTPS (step 5 in #12). Use `-p 8787:8787` to reach it from your home
  network directly.

### As a systemd service (Quadlet)

Rootless Podman can run it as a user service. Save this as
`~/.config/containers/systemd/recolo.container`:

```ini
[Unit]
Description=Recolo server

[Container]
Image=ghcr.io/luminoowo/recolo-server:latest
ContainerName=recolo
Volume=recolo-data:/data
PublishPort=127.0.0.1:8787:8787
AutoUpdate=registry
# For updates from the app (see below)
Pull=newer
Environment=RECOLO_UPDATE_ON_RESTART=1

[Service]
Restart=always
TimeoutStartSec=900

[Install]
WantedBy=default.target
```

Then:

```sh
systemctl --user daemon-reload
systemctl --user start recolo
loginctl enable-linger "$USER"     # keep it running when you're logged out
```

`podman auto-update` (or the `podman-auto-update.timer`) pulls new images when they're published.

### Update it from the app

With the service above, an admin device (step 3) can update the server in **⚙ Settings → Server → Updates**. The server
then ends itself, systemd starts it again, and `Pull=newer` makes Podman get the newest image first (without a connection
it starts the one it has). The container gets no rights on the host for this. It's back within seconds, plus the
time the download takes; devices keep working meanwhile and sync afterwards.

For a service file from before 0.26.0, put the additions in a file of their own (Podman 5 or newer; else add them to the
service file):

```sh
mkdir -p ~/.config/containers/systemd/recolo.container.d
cat > ~/.config/containers/systemd/recolo.container.d/update.conf <<'EOF'
[Container]
Pull=newer
Environment=RECOLO_UPDATE_ON_RESTART=1

[Service]
Restart=always
TimeoutStartSec=900
EOF
systemctl --user daemon-reload && systemctl --user restart recolo
```

Only set `RECOLO_UPDATE_ON_RESTART` when something starts the server again. Docker and a plain `podman run --restart=always`
restart the same image, so there updates stay a job for the command line. If a new version ever fails to start, use
an earlier image: every build is also tagged with the first 12 characters of its commit, `recolo-server:<commit>`.

## 3. Make device tokens

Every device and browser logs in with its own token. Make them on the server:

```sh
podman exec recolo recolo-server token add "main PC"
podman exec recolo recolo-server token add "laptop"
podman exec recolo recolo-server token add "phone"
podman exec recolo recolo-server token list
podman exec recolo recolo-server token rm "phone"     # e.g. a lost phone
podman exec recolo recolo-server ai list              # AI apps connected over OAuth
podman exec recolo recolo-server ai rm all            # disconnect them
```

**For voice assistants and automations** make tokens that can only hand in notes (`token add <name> --notes-only`), see
[voice.md](voice.md).

**From the app instead:** make one device an admin, and it can do all of this in **⚙ Settings → Server**: make and
remove tokens, disconnect AI apps, change the file limit, look for new app versions, update the server. Only the server itself can make
a device an admin, and admins can only be removed there, so a lost phone can't lock you out:

```sh
podman exec recolo recolo-server token admin "main PC"         # --off: an ordinary device again
```

A token is shown only once; only its hash is stored. Open `http://<server>:8787/`, paste a token,
and you're in. The browser remembers the login (a cookie) until you log out (⚙ Settings).

## 4. Connect your devices

In the Recolo app on each computer and phone: **⚙ Settings → Sync with your server**, enter the
server's address (e.g. `recolo.example.com`; `https://` is added) and that device's token, then
**Connect**. From then on:

- Every change is sent within a few seconds, and changes from other devices arrive within about a
  second while the app is open (it listens to the server).
- **Offline is fine:** keep working; everything is sent when the server is reachable again. If two
  devices changed the same pin meanwhile, the newer change wins; different pins are simply merged.
- Boards that exist on both sides when you connect are merged, not replaced.
- Pictures sync too. File and folder pins point to paths on the computer that pinned them, so they
  only open there.
- Large files (videos) travel in parts of 32 MB, so they also get through proxies that cap a request
  (Cloudflare: 100 MB) and go on after an interruption. A file may have up to 4 GB;
  Settings → Server (as an admin, see step 3) or `RECOLO_MAX_FILE_MB` changes that (`0`: no limit), e.g. `Environment=RECOLO_MAX_FILE_MB=8192`.
- Deleting a board deletes it everywhere (each device moves it to its own trash folder, so it can
  be recovered by hand).
- A dot on the ⚙ button shows the state: green synced, blue syncing, grey offline, amber a problem
  (hover it, or open Settings, for details). **Stop syncing** keeps the boards on the device and on
  the server.

### Connect claude.ai

claude.ai can use the boards you share with AI, as a connector: <https://claude.ai/customize/connectors> → + Add → Add custom connector → `https://<your server>/mcp` (OAuth, automatic registration), then approve with a device token. Details:
[connect-ai.md](connect-ai.md#claudeai-and-the-claude-apps-connector). It needs the server
reachable over HTTPS from the internet (next section). If the address the server sees differs
from the public one (an unusual proxy), set `RECOLO_PUBLIC_URL=https://recolo.example.com`.

### Get the apps from your server

The server mirrors the app builds (the newest release of this repository) and offers them at
**`/downloads/`**, e.g. `https://recolo.example.com/downloads/` or, at home and fastest,
`http://<server's LAN address>:8790/downloads/`. No login needed (they're public builds). It
checks GitHub every 30 minutes; a new build appears once it's fully downloaded. Settings:
`RECOLO_DOWNLOADS=off` switches it off, `RECOLO_RELEASES_REPO` picks another repository and
`RECOLO_RELEASES_TAG` a release by its tag (default `latest`, the newest release; `dev` for
the development builds). The files are kept in `<data>/.server/downloads`.

## 5. Reach it from anywhere (HTTPS)

Keep the port private and put HTTPS in front. Two easy ways:

- **Cloudflare Tunnel** (needs a domain on Cloudflare): in Zero Trust → Networks → Tunnels, pick or
  create a tunnel running on the server, add a *Public hostname* such as `recolo.example.com`
  with the service `HTTP` → `127.0.0.1:8787` (or the port you published). Use `127.0.0.1`, not
  `localhost`: cloudflared may try IPv6 (`::1`) first, which rootless Podman doesn't forward (502).
  No slash at the end; Cloudflare refuses it.
- **Tailscale** (no domain): `tailscale serve --bg 8787` makes it reachable at
  `https://<server>.<tailnet>.ts.net` for your own devices; `tailscale funnel` makes it public.

Every request still needs a device token, wherever it comes from.

## 6. Good to know

- **Live:** changes from other devices and tabs show up on their own (within about a second).
- **On the web page** there are no file pins from your computer and no video conversion: those
  need the desktop app. Links open in a new tab.
- **The `recolo` command** is in the image too: `podman exec recolo recolo boards`,
  `podman exec recolo recolo -b "Ideas" ls`.
- **Backups:** copy the volume (`podman volume export recolo-data > recolo-backup.tar`), or
  back up `/data` from inside the container.
- **Checking a server:** `packaging/server/smoke-test.sh <url> <token>` runs the same checks CI does.
