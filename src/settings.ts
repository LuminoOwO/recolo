// The Settings window (per computer): syncing with your server, the board folder, and converting
// videos the app can't play with ffmpeg (plus the cache of those conversions).

import { cutsOff } from "./youtube";
import { android, api, inTauri, onServer, onSyncStatus, serverDevice, serverLogout, type CacheInfo, type Settings, type ServerInfo, type SyncStatus } from "./api";
import { esc, h, toast } from "./ui";
import { GRID_SIZES, loadGrid, saveGrid } from "./grid";
import { loadVoice, saveVoice, understand, voiceLang, WORDS, type Meant, type VoicePrefs, type WordKey } from "./commands";
import { REPEATS, when } from "./remind";
import { COMMANDS, addKey, anyChanged, commandFor, isChanged, isReserved, keysOf, pressed, removeKey, resetKeys, showKey } from "./keys";

const size = (b: number) => (b >= 1024 ** 3 ? `${(b / 1024 ** 3).toFixed(1)} GB` : `${Math.round(b / 1024 ** 2)} MB`);

const ago = (ms: number) => {
  const s = Math.max(0, Math.round((Date.now() - ms) / 1000));
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return new Date(ms).toLocaleDateString();
};

/** One line for a sync status (Settings, the ⚙ button's tooltip). */
export function syncLine(st: SyncStatus): string {
  switch (st.state) {
    case "off":
      return "Not syncing";
    case "syncing":
      return "Syncing…";
    case "ok":
      return st.last_ok ? `Synced ${ago(st.last_ok)}` : "Synced";
    case "offline":
      return `Offline${st.last_ok ? `, last synced ${ago(st.last_ok)}` : ""}. Changes are kept and sent when the server is back.`;
    default:
      return `Problem: ${st.message}`;
  }
}

let syncListeners: ((s: SyncStatus) => void)[] = [];
let syncListening = false;
/** Calls `f` with every new sync status (once for the whole app). */
export function watchSync(f: (s: SyncStatus) => void): () => void {
  syncListeners.push(f);
  if (!syncListening) {
    syncListening = true;
    onSyncStatus((st) => syncListeners.forEach((g) => g(st))).catch(() => {});
  }
  return () => (syncListeners = syncListeners.filter((g) => g !== f));
}

/** The "Sync with your server" part of the Settings window. */
function syncSection(box: HTMLElement, first: SyncStatus): () => void {
  let st = first;
  const render = () => {
    const r = st.last;
    const did = r
      ? [
          r.received && `${r.received} board${r.received === 1 ? "" : "s"} updated here`,
          r.sent && `${r.sent} sent`,
          r.pictures_down + r.pictures_up && `${r.pictures_down + r.pictures_up} picture${r.pictures_down + r.pictures_up === 1 ? "" : "s"}`,
          r.deleted_here + r.deleted_there && `${r.deleted_here + r.deleted_there} deleted`,
        ].filter(Boolean).join(", ")
      : "";
    box.innerHTML = st.state === "off"
      ? `<p class="set-hint">Keep your boards on your own server (<code>recolo-server</code>, see the guide in
          <code>docs/server.md</code>) and in sync on all your devices. Make a token for this device on the server:
          <code>recolo-server token add "laptop"</code>.</p>
        <div class="field-row-stacked"><label for="s-sync-url">Server address</label>
          <input id="s-sync-url" placeholder="recolo.example.com" autocomplete="url" spellcheck="false"/></div>
        <div class="field-row-stacked"><label for="s-sync-token">This device's token</label>
          <input id="s-sync-token" type="password" placeholder="pb_…" autocomplete="off" spellcheck="false"/></div>
        <div class="set-cache"><span id="s-sync-msg"></span><button id="s-sync-go">Connect</button></div>`
      : `<p class="set-cur">Server: <code>${esc(st.server)}</code>${st.device ? `, as <b>${esc(st.device)}</b>` : ""}</p>
        <p class="set-ff ${st.state === "ok" ? "ok" : st.state === "syncing" ? "" : "missing"}" id="s-sync-state">${esc(syncLine(st))}${did && st.state === "ok" ? ` <span class="set-hint">(last round: ${esc(did)})</span>` : ""}</p>
        ${r?.waiting?.length ? `<p class="set-hint" id="s-sync-waiting">${r.waiting.length === 1 ? "1 picture is" : `${r.waiting.length} pictures are`} still on the way from the device that added ${r.waiting.length === 1 ? "it" : "them"}.</p>` : ""}
        <div class="set-cache"><span>Boards sync by themselves, also after being offline.</span><button id="s-sync-now">Sync now</button><button id="s-sync-off">Stop syncing</button></div>`;
    box.querySelector("#s-sync-go")?.addEventListener("click", connect);
    box.querySelectorAll("#s-sync-url, #s-sync-token").forEach((el) => el.addEventListener("keydown", (e) => {
      if ((e as KeyboardEvent).key === "Enter") {
        e.preventDefault();
        e.stopPropagation();
        connect();
      }
    }));
    box.querySelector("#s-sync-now")?.addEventListener("click", () => api.syncNow().catch((e) => toast(String(e), "error")));
    box.querySelector("#s-sync-off")?.addEventListener("click", async () => {
      try {
        st = await api.syncDisconnect();
        render();
        box.querySelector<HTMLElement>("#s-sync-url")?.focus();
        toast("This device stopped syncing. Your boards stay here and on the server.");
      } catch (e) {
        toast(String(e), "error");
      }
    });
  };
  const connect = async () => {
    const url = box.querySelector<HTMLInputElement>("#s-sync-url")!.value;
    const token = box.querySelector<HTMLInputElement>("#s-sync-token")!.value;
    const msg = box.querySelector<HTMLElement>("#s-sync-msg")!;
    const btn = box.querySelector<HTMLButtonElement>("#s-sync-go")!;
    msg.className = "";
    msg.textContent = "Checking…";
    btn.disabled = true;
    try {
      st = await api.syncConnect(url, token);
      render();
      box.querySelector<HTMLElement>("#s-sync-now")?.focus();
    } catch (e) {
      msg.className = "set-err";
      msg.textContent = String(e);
      btn.disabled = false;
    }
  };
  render();
  return watchSync((s) => {
    // Don't wipe what's being typed into the form.
    if (st.state === "off" && s.state === "off") return;
    const had = box.contains(document.activeElement) ? document.activeElement?.id : "";
    st = s;
    render();
    if (had) (box.querySelector<HTMLElement>(`#${had}`) ?? box.querySelector<HTMLElement>("button, input"))?.focus();
  });
}

/** Whether version `a` (1.2.3) is newer than `b`. */
function isNewer(a: string, b: string) {
  const [x, y] = [a, b].map((v) => v.split(".").map((n) => parseInt(n) || 0));
  for (let i = 0; i < 3; i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) > (y[i] ?? 0);
  return false;
}

/** "Server": for admins, looking after the server (its devices, AI apps and limits); see admin.rs. */
async function adminSection(box: HTMLElement) {
  let info: ServerInfo;
  const when = (t: number) => (t ? ago(t) : "never");
  const load = async () => {
    try {
      info = await api.serverInfo();
      render();
    } catch (e) {
      box.innerHTML = `<p class="set-hint">${esc(String(e))}</p>`;
    }
  };
  const say = (text: string, bad = false) => {
    const m = box.querySelector<HTMLElement>("#s-adm-msg")!;
    m.textContent = text;
    m.classList.toggle("set-err", bad);
  };
  /** The server ends itself, systemd starts it again from the newest image; waits until it answers again. */
  const update = async (b: HTMLButtonElement) => {
    const before = info, m = box.querySelector<HTMLElement>("#s-adm-up-msg")!;
    b.classList.remove("sure");
    b.disabled = true;
    b.textContent = "Updating…";
    const tell = (text: string, bad = false) => {
      m.textContent = text;
      m.classList.toggle("set-err", bad);
    };
    try {
      await api.serverDo("update");
    } catch (e) {
      b.disabled = false;
      b.textContent = "Update the server";
      return tell(String(e), true);
    }
    tell("Getting the newest version and restarting. This can take a few minutes; your boards stay usable meanwhile.");
    for (const end = Date.now() + 10 * 60_000; Date.now() < end && m.isConnected; ) {
      await new Promise((r) => setTimeout(r, 2000));
      const now = await api.serverInfo().catch(() => null);
      if (!now?.started || now.started === before.started || !m.isConnected) continue;
      info = now;
      render();
      const said = box.querySelector<HTMLElement>("#s-adm-up-msg");
      if (said) said.textContent = now.version === before.version ? `The server restarted. ${now.version} is still the newest version it could get.` : `The server runs Recolo ${now.version} now.${inTauri ? "" : " Reload this page to get its new version too."}`;
      return;
    }
    if (m.isConnected) tell("The server hasn't come back after 10 minutes. Look at its service there (systemctl --user status).", true);
  };
  // `fresh`: a token just made, shown until the section is drawn again.
  const render = (fresh?: { name: string; token: string; notes_only?: boolean }) => {
    if (!info.admin) {
      box.innerHTML = `<p class="set-hint">Devices, tokens and limits can be managed here once this device is an admin. Only the
        server itself can make it one:</p><p class="set-cur"><code>recolo-server token admin "${esc(info.device)}"</code></p>
        <p class="set-hint">In a container: put <code>podman exec</code> and the container's name in front.
          The server runs Recolo ${esc(info.version)}.</p>`;
      return;
    }
    const gb = info.max_file_mb! >= 1024 && info.max_file_mb! % 1024 === 0, d = info.downloads, newer = !!d?.version && isNewer(d.version, info.version);
    box.innerHTML = `
      <p class="set-cur">Recolo ${esc(info.version)}, ${info.boards} board${info.boards === 1 ? "" : "s"}, ${size(info.bytes!)}${info.download_bytes ? ` (and ${size(info.download_bytes)} of apps to download)` : ""}</p>
      ${info.updates === undefined ? "" : `<h4>Updates</h4>
      <div class="set-cache"><span id="s-adm-up-msg" role="status">${newer ? `<b>Recolo ${esc(d!.version!)} is out.</b>` : d?.version ? "This is the newest version." : ""}${info.updates ? "" : ` To update the server from here, its service file needs a few more lines once, see <code>docs/server.md</code>.`}</span>${info.updates ? `<button id="s-adm-up">Update the server</button>` : ""}</div>`}
      <h4>Devices</h4>
      ${info.devices!.map((t) => `<div class="field-row adm-row" data-name="${esc(t.name)}"><span class="adm-what"><b>${esc(t.name)}</b>${t.me ? " (this device)" : ""}${t.admin ? ` <small class="adm-tag">admin</small>` : t.notes_only ? ` <small class="adm-tag">only hands in notes</small>` : ""}<small>last used: ${when(t.last_used)}</small></span>${t.admin ? "" : `<button data-rm="remove-device">Remove</button>`}</div>`).join("")}
      ${fresh
        ? `<div class="adm-fresh" role="status"><p>Token for <b>${esc(fresh.name)}</b>. It's shown only now: enter it ${fresh.notes_only ? "in the assistant or automation" : "on that device"}.</p>
            <div class="field-row"><input id="s-adm-token" readonly value="${esc(fresh.token)}" aria-label="Token"/><button id="s-adm-copy">Copy</button></div></div>`
        : ""}
      <div class="field-row adm-add"><input id="s-adm-name" maxlength="60" placeholder="Name of a new device" aria-label="Name of a new device" autocomplete="off" spellcheck="false"/><button id="s-adm-add">Make a token</button></div>
      <div class="field-row"><input type="checkbox" id="s-adm-notes"/><label for="s-adm-notes">It may only hand in notes (for voice assistants and automations, see <code>docs/voice.md</code>)</label></div>
      <h4>AI apps</h4>
      ${info.ai!.map((g) => `<div class="field-row adm-row" data-id="${esc(g.id)}"><span class="adm-what"><b>${esc(g.name)}</b><small>approved on ${esc(g.device)}, last used: ${when(g.last_used)}</small></span><button data-rm="remove-ai">Disconnect</button></div>`).join("") || `<p class="set-hint">None connected.</p>`}
      <h4>Files</h4>
      <div class="field-row"><label for="s-adm-max">Largest file</label><input type="number" id="s-adm-max" min="0" step="any" value="${gb ? info.max_file_mb! / 1024 : info.max_file_mb}" ${info.max_file_fixed ? "disabled" : ""}/>
        <select id="s-adm-unit" aria-label="Unit" ${info.max_file_fixed ? "disabled" : ""}><option ${gb ? "" : "selected"}>MB</option><option ${gb ? "selected" : ""}>GB</option></select><span>${info.max_file_fixed ? "(set by RECOLO_MAX_FILE_MB on the server)" : "(0: no limit)"}</span></div>
      ${d ? `<div class="set-cache"><span>Apps to download: ${d.title ? `${esc(d.title)}, ` : ""}${d.files} files, checked ${when(d.checked)}${d.error ? `. ${esc(d.error)}` : ""}</span><button id="s-adm-dl">Check now</button></div>` : ""}
      <div class="set-cache"><span id="s-adm-msg" role="status"></span></div>`;
    box.closest("#settings")?.querySelector("#s-find")?.dispatchEvent(new Event("input")); // keeps a search filtered
    const act = async (action: string, args: Record<string, unknown>, done: string) => {
      try {
        const r = await api.serverDo<{ name: string; token: string }>(action, args);
        info = await api.serverInfo();
        render(action === "add-device" ? { ...r, notes_only: !!args.notes_only } : undefined);
        say(done);
        return true;
      } catch (e) {
        say(String(e), true);
        return false;
      }
    };
    const up = box.querySelector<HTMLButtonElement>("#s-adm-up");
    up?.addEventListener("click", () => {
      if (up.classList.contains("sure")) return void update(up);
      up.classList.add("sure");
      up.textContent = "Restart it now?";
      setTimeout(() => up.classList.contains("sure") && (up.classList.remove("sure"), (up.textContent = "Update the server")), 4000);
    });
    // Removing asks on the button itself: the first press arms it for a few seconds.
    box.querySelectorAll<HTMLButtonElement>("[data-rm]").forEach((b) => {
      const word = b.textContent!;
      b.addEventListener("click", () => {
        const row = b.closest<HTMLElement>(".adm-row")!;
        if (!b.classList.contains("sure")) {
          b.classList.add("sure");
          b.textContent = "Sure?";
          setTimeout(() => (b.classList.remove("sure"), (b.textContent = word)), 4000);
          return;
        }
        const name = row.querySelector("b")!.textContent!;
        act(b.dataset.rm!, { name: row.dataset.name, id: row.dataset.id }, b.dataset.rm === "remove-ai" ? `${name} is disconnected.` : `${name} can't reach the server any more. Boards already on it stay there.`)
          .then((ok) => ok && box.querySelector<HTMLElement>("#s-adm-name")?.focus());
      });
    });
    const name = box.querySelector<HTMLInputElement>("#s-adm-name")!;
    const add = async () => {
      if (await act("add-device", { name: name.value, notes_only: box.querySelector<HTMLInputElement>("#s-adm-notes")!.checked }, "")) box.querySelector<HTMLInputElement>("#s-adm-token")!.select();
    };
    box.querySelector("#s-adm-add")!.addEventListener("click", add);
    name.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      e.stopPropagation();
      add();
    });
    box.querySelector("#s-adm-copy")?.addEventListener("click", async () => {
      const t = box.querySelector<HTMLInputElement>("#s-adm-token")!;
      t.select();
      await navigator.clipboard.writeText(t.value).catch(() => document.execCommand("copy"));
      say("Copied.");
    });
    const max = box.querySelector<HTMLInputElement>("#s-adm-max")!, unit = box.querySelector<HTMLSelectElement>("#s-adm-unit")!;
    const setMax = () => {
      const mb = Math.round(Number(max.value) * (unit.value === "GB" ? 1024 : 1));
      if (max.value.trim() === "" || !(mb >= 0)) return say("How large may a file be?", true);
      act("max-file", { mb }, mb ? `Files up to ${size(mb * 2 ** 20)} are taken now.` : "Files of any size are taken now.");
    };
    max.addEventListener("change", setMax);
    unit.addEventListener("change", setMax);
    box.querySelector("#s-adm-dl")?.addEventListener("click", () => act("check-downloads", {}, "Looking for new app versions. New ones appear once they're downloaded."));
  };
  box.innerHTML = `<p class="set-hint">Asking the server…</p>`;
  await load();
}
const adminFieldset = (tab: string) => `<fieldset data-tab="${tab}" data-find="admin update restart devices tokens remove phone lost ai apps file size limit version storage">
        <legend>Look after the server</legend>
        <div id="s-admin"></div>
      </fieldset>`;

/** "Board": pin snapping, the grid and string fading (this device; takes effect right away). */
function gridFieldset(): string {
  const g = loadGrid();
  const names: Record<number, string> = { 20: "Small (20)", 40: "Medium (40)", 80: "Large (80)" };
  return `<fieldset data-tab="Board" data-find="guides raster lines snapping align link preview thumbnail video player embed 3d depth shadows theme boards list explorer start menu">
        <legend>Board</legend>
        <div class="field-row"><label for="s-boards">Boards list</label>
          <select id="s-boards"><option value="explorer" ${g.boards === "explorer" ? "selected" : ""}>Explorer window</option><option value="start" ${g.boards === "start" ? "selected" : ""}>Start menu</option></select></div>
        <div class="field-row"><input type="checkbox" id="s-hold" ${g.hold ? "checked" : ""}/><label for="s-hold">Hold the mouse on the cork, then drag, to select (touch screens always can)</label></div>
        <div class="field-row"><input type="checkbox" id="s-deep" ${g.deep ? "checked" : ""}/><label for="s-deep">3D look: pushpins, paper and strings stand out from the cork${matchMedia("(pointer: coarse)").matches ? "" : " (the 3D view: press 3)"}</label></div>
        <div class="field-row"><input type="checkbox" id="s-fade" ${g.fade ? "checked" : ""}/><label for="s-fade">Fade strings where they cross text</label></div>
        <div class="field-row"><input type="checkbox" id="s-previews" ${g.previews ? "checked" : ""}/><label for="s-previews">New links load their title and picture from the page</label></div>
        <div class="field-row"><input type="checkbox" id="s-tube" ${g.tube ? "checked" : ""}/><label for="s-tube">Play YouTube videos in Recolo instead of the browser${cutsOff ? " (in the Linux app YouTube often stops them after a minute)" : ""}</label></div>
        <div class="field-row"><input type="checkbox" id="s-pin-snap" ${g.pins ? "checked" : ""}/><label for="s-pin-snap">Snap pins to each other (blue guide lines; hold Alt to place freely)</label></div>
        <div class="field-row"><input type="checkbox" id="s-grid" ${g.on ? "checked" : ""}/><label for="s-grid">Grid: show the lines and snap pins and folder edges to them (hold Alt to place freely)</label></div>
        <div class="field-row"><label for="s-grid-size">Spacing</label>
          <select id="s-grid-size">${GRID_SIZES.map((n) => `<option value="${n}" ${n === g.size ? "selected" : ""}>${names[n]}</option>`).join("")}</select></div>
      </fieldset>`;
}
function bindGrid(win: HTMLElement) {
  const read = () => ({
    on: win.querySelector<HTMLInputElement>("#s-grid")!.checked,
    size: Number(win.querySelector<HTMLSelectElement>("#s-grid-size")!.value),
    fade: win.querySelector<HTMLInputElement>("#s-fade")!.checked,
    pins: win.querySelector<HTMLInputElement>("#s-pin-snap")!.checked,
    hold: win.querySelector<HTMLInputElement>("#s-hold")!.checked,
    previews: win.querySelector<HTMLInputElement>("#s-previews")!.checked,
    tube: win.querySelector<HTMLInputElement>("#s-tube")!.checked,
    deep: win.querySelector<HTMLInputElement>("#s-deep")!.checked,
    boards: win.querySelector<HTMLSelectElement>("#s-boards")!.value as "explorer" | "start",
  });
  win.querySelectorAll("#s-boards, #s-hold, #s-deep, #s-fade, #s-previews, #s-tube, #s-pin-snap, #s-grid, #s-grid-size").forEach((el) => el.addEventListener("change", () => saveGrid(read())));
}

/** "Voice": what spoken notes may do (this device; takes effect right away). */
function voiceFieldset(): string {
  const v = loadVoice();
  const ask: [VoicePrefs["ask"], string][] = [["always", "Always ask where it goes"], ["unclear", "Ask only when I didn't say it"], ["never", "Never ask (unclear ones wait in the tray)"]];
  return `<fieldset data-tab="Voice" data-find="speech microphone speak assistant commands language words">
        <legend>Voice notes</legend>
        <div class="field-row"><label for="s-v-ask">After speaking</label>
          <select id="s-v-ask">${ask.map(([id, name]) => `<option value="${id}" ${id === v.ask ? "selected" : ""}>${name}</option>`).join("")}</select></div>
        <div class="field-row"><label for="s-v-lang">Language</label><input id="s-v-lang" value="${esc(v.lang)}" placeholder="${esc(navigator.language)}" maxlength="20" autocomplete="off" spellcheck="false"/><span id="s-v-lang-is"></span></div>
        <div class="field-row"><input type="checkbox" id="s-v-cmd" ${v.commands ? "checked" : ""}/><label for="s-v-cmd">Understand commands, like "remind me tomorrow at 8 to water the plants" or "add milk to shopping"</label></div>
        ${android ? `<p class="set-hint">Hold Recolo's icon for "Voice note", or add its tile to the quick settings. Recolo can also be the phone's assistant: Android settings → Apps → Default apps → Digital assistant app.</p>` : inTauri ? `<p class="set-hint">This app can't turn speech into text, so voice notes are kept as sound here. Commands work on phones and in browsers that can.</p>` : ""}
        <details id="s-v-words"><summary>The words for commands</summary>
          <p class="set-hint">For other languages, or your own way of saying it. Commas between them; empty: the standard ones.</p>
          ${(Object.keys(WORDS) as WordKey[]).map((k) => `<div class="field-row v-word"><label for="s-v-${k}">${esc(WORDS[k][0])}</label><input id="s-v-${k}" data-word="${k}" value="${esc(v.words[k] === WORDS[k][1] ? "" : v.words[k])}" placeholder="${esc(WORDS[k][1])}" autocomplete="off" spellcheck="false"/></div>`).join("")}
        </details>
        <div class="field-row v-try"><label for="s-v-try">Try it</label><input id="s-v-try" placeholder="remind me on Friday at 6 pm to call Sam" autocomplete="off"/></div>
        <p class="set-hint" id="s-v-means" role="status"></p>
      </fieldset>`;
}
function bindVoice(win: HTMLElement) {
  const get = <T extends HTMLElement>(id: string) => win.querySelector<T>(`#${id}`)!;
  const words = [...win.querySelectorAll<HTMLInputElement>("[data-word]")];
  const read = (): VoicePrefs => ({
    commands: get<HTMLInputElement>("s-v-cmd").checked,
    ask: get<HTMLSelectElement>("s-v-ask").value as VoicePrefs["ask"],
    lang: get<HTMLInputElement>("s-v-lang").value.trim(),
    words: Object.fromEntries(words.map((i) => [i.dataset.word, i.value.trim() || WORDS[i.dataset.word as WordKey][1]])) as VoicePrefs["words"],
  });
  const names: Record<Meant["what"], string> = { note: "A note", remind: "A reminder", alarm: "An alarm", list: "A checklist", add: "Added", open: "Opens", search: "Searches for" };
  const show = () => {
    const v = read(), said = get<HTMLInputElement>("s-v-try").value.trim();
    const lang = voiceLang(v), wrong = v.lang && lang === "en" && !/^en\b/i.test(v.lang);
    let name = "";
    try {
      name = new Intl.DisplayNames(["en"], { type: "language" }).of(lang) ?? "";
    } catch {}
    get("s-v-lang-is").textContent = wrong ? "Not a language code (en, fr, pt-BR…)" : name;
    get("s-v-words").classList.toggle("off", !v.commands);
    const m = said ? understand(said, v) : null;
    get("s-v-means").textContent = !m ? "" : [names[m.what], m.what === "open" ? "" : `"${m.text.replace(/\n/g, ", ")}"`, m.target && `${m.what === "add" ? "to " : ""}"${m.target}"`, m.remind && `${when(m.remind.at)}${m.remind.repeat ? ` (${REPEATS.find(([id]) => id === m.remind!.repeat)![1].toLowerCase()})` : ""}`].filter((x) => x && x !== '""').join(" ");
  };
  win.querySelectorAll("#s-v-cmd, #s-v-ask, #s-v-lang, [data-word]").forEach((el) => el.addEventListener("input", () => (saveVoice(read()), show())));
  get("s-v-try").addEventListener("input", show);
  show();
}

let lastTab = "Board";
/** Turns the window's sections (fieldsets with data-tab) into tabs with a search box over them. While
 * something is typed, every section with a match shows, whichever tab it's on, and the lines that
 * match are marked. */
function addTabs(win: HTMLElement, first = lastTab) {
  const body = win.querySelector<HTMLElement>(".window-body")!;
  const sets = [...body.querySelectorAll<HTMLElement>("fieldset[data-tab]")];
  const names = [...new Set(sets.map((f) => f.dataset.tab!))];
  const top = h("div", { class: "set-top" });
  top.innerHTML = `<menu role="tablist" aria-label="Settings">${names.map((n) => `<button role="tab" id="s-tab-${n.toLowerCase()}" aria-controls="s-panel">${n}</button>`).join("")}</menu>
    <input id="s-find" type="search" placeholder="Search settings" aria-label="Search settings" autocomplete="off"/>`;
  const panel = h("div", { id: "s-panel", role: "tabpanel" });
  const none = h("p", { class: "set-none", hidden: "" });
  none.textContent = "No setting found.";
  sets[0].before(top, panel);
  panel.append(...sets, none);
  const find = top.querySelector<HTMLInputElement>("#s-find")!;
  const tabs = [...top.querySelectorAll<HTMLButtonElement>("[role=tab]")];
  const show = (name: string) => {
    lastTab = name;
    find.value = "";
    draw();
    panel.scrollTop = 0;
  };
  const draw = () => {
    const words = find.value.toLowerCase().split(/\s+/).filter(Boolean);
    const hit = (t: string) => words.every((w) => t.toLowerCase().includes(w));
    panel.querySelectorAll(".set-hit").forEach((e) => e.classList.remove("set-hit"));
    let found = 0;
    for (const f of sets) {
      const on = words.length ? hit(`${f.dataset.tab} ${f.dataset.find} ${f.textContent}`) : f.dataset.tab === lastTab;
      f.hidden = !on;
      if (!on) continue;
      found++;
      const rows = [...f.querySelectorAll<HTMLElement>(".field-row, .field-row-stacked")];
      const hits = words.length ? rows.filter((row) => hit(row.textContent ?? "")) : [];
      // Long lists (data-rows) show only the lines that match; elsewhere those are marked.
      const list = f.dataset.rows !== undefined;
      rows.forEach((row) => {
        if (list) row.hidden = hits.length > 0 && !hits.includes(row);
        else row.classList.toggle("set-hit", hits.includes(row));
      });
    }
    none.hidden = found > 0;
    tabs.forEach((t, i) => {
      const on = !words.length && names[i] === lastTab;
      t.setAttribute("aria-selected", String(on));
      t.tabIndex = on || (words.length && !i) ? 0 : -1;
    });
  };
  tabs.forEach((t, i) => {
    t.addEventListener("click", () => show(names[i]));
    t.addEventListener("keydown", (e) => {
      const to = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : null;
      if (to === null) return;
      e.preventDefault();
      const n = (to + tabs.length) % tabs.length;
      show(names[n]);
      tabs[n].focus();
    });
  });
  find.addEventListener("input", draw);
  win.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
      e.preventDefault();
      find.focus();
      find.select();
    } else if (e.target === find && find.value && (e.key === "Escape" || e.key === "Enter")) {
      // Esc empties the search first; Enter keeps the window open (it would save and close).
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.key === "Escape") (find.value = ""), draw();
    }
  });
  if (!names.includes(first)) first = names.includes(lastTab) ? lastTab : names[0];
  show(first);
}

/** "Shortcuts": every command with its keys (this device; takes effect right away). Phones have none. */
function keysFieldset(): string {
  if (matchMedia("(max-width: 560px) and (pointer: coarse)").matches) return "";
  return `<fieldset data-tab="Shortcuts" data-find="keyboard keys hotkeys" data-rows>
        <legend>Keyboard shortcuts</legend>
        <p class="set-hint">Press + to give a command another key, × to take one away. Arrow keys, Tab, Esc, Space and
          copy / cut / paste always stay the same.</p>
        <div id="s-keys"></div>
        <div class="set-cache"><span></span><button id="s-keys-reset">Reset all shortcuts</button></div>
      </fieldset>`;
}
function bindKeys(win: HTMLElement): () => void {
  const box = win.querySelector<HTMLElement>("#s-keys");
  if (!box) return () => {};
  const all = win.querySelector<HTMLButtonElement>("#s-keys-reset")!;
  // Waiting for a key for this command; `clash`: the key pressed belongs to another one.
  let wait = "", clash = "", note = "";
  const render = (focus = "") => {
    box.innerHTML = COMMANDS.map((c) => {
      const keys = keysOf(c.id).map((k) => `<span class="key"><kbd>${esc(showKey(k))}</kbd><button data-del="${esc(k)}" aria-label="Take ${esc(showKey(k))} away from ${esc(c.what)}">×</button></span>`).join("");
      const other = clash ? commandFor(clash) : undefined;
      const right = wait !== c.id
        ? `${keys}<button data-add aria-label="Add a key: ${esc(c.what)}" title="Add a key">+</button>${isChanged(c.id) ? `<button data-reset title="Back to the usual keys">Reset</button>` : ""}`
        : other
          ? `<span class="key-ask"><kbd>${esc(showKey(clash))}</kbd> is taken: ${esc(other.what.split(/[:(]/)[0].trim())}.</span><button data-take>Use it here</button><button data-stop>Cancel</button>`
          : `<span class="key-ask" role="status">${note ? `${esc(note)} ` : ""}Press the new keys…</span><button data-stop>Cancel</button>`;
      return `<div class="field-row key-row" data-cmd="${c.id}"><span class="key-what">${esc(c.what)}</span><span class="key-keys">${right}</span></div>`;
    }).join("");
    all.disabled = !anyChanged();
    win.querySelector("#s-find")?.dispatchEvent(new Event("input")); // keeps a search filtered
    if (focus) box.querySelector<HTMLElement>(focus)?.focus();
  };
  const stop = () => {
    const id = wait;
    wait = clash = note = "";
    render(`[data-cmd="${id}"] [data-add]`);
  };
  box.addEventListener("click", (e) => {
    const b = (e.target as Element).closest("button"), id = b?.closest<HTMLElement>("[data-cmd]")?.dataset.cmd;
    if (!b || !id) return;
    if (b.dataset.del !== undefined) removeKey(id, b.dataset.del);
    else if (b.dataset.reset !== undefined) resetKeys(id);
    else if (b.dataset.take !== undefined) {
      addKey(id, clash);
      return stop();
    } else if (b.dataset.stop !== undefined) return stop();
    else (wait = id), (clash = note = "");
    if (b.dataset.add === undefined) wait = clash = note = "";
    render(`[data-cmd="${id}"] [data-${wait ? "stop" : "add"}]`);
  });
  all.addEventListener("click", () => {
    resetKeys();
    wait = clash = note = "";
    render();
  });
  // Before everything else, so the pressed keys do nothing but land here.
  const grab = (e: KeyboardEvent) => {
    if (!wait || clash || !win.isConnected) return;
    const key = pressed(e);
    e.preventDefault();
    e.stopImmediatePropagation();
    if (!key) return;
    if (key === "Escape") return stop();
    if (isReserved(key)) note = `${showKey(key)} can't be changed.`;
    else if (keysOf(wait).includes(key)) return stop();
    else if (commandFor(key)) clash = key;
    else {
      addKey(wait, key);
      return stop();
    }
    render(`[data-cmd="${wait}"] [data-${clash ? "take" : "stop"}]`);
  };
  addEventListener("keydown", grab, true);
  render();
  return () => removeEventListener("keydown", grab, true);
}

/** As the web page of recolo-server: who is logged in, and logging out. */
function serverSettings() {
  const shade = h("div", { class: "shade" });
  const win = h("div", { id: "settings", class: "window active pb-dialog", role: "dialog", "aria-label": "Settings" });
  win.innerHTML = `
    <div class="title-bar"><div class="title-bar-text">Settings</div>
      <div class="title-bar-controls"><button aria-label="Close" data-x></button></div></div>
    <div class="window-body has-space">
      ${gridFieldset()}
      ${voiceFieldset()}
      ${keysFieldset()}
      <fieldset data-tab="Server" data-find="account apps download android token">
        <legend>Recolo on your server</legend>
        <p>This browser is logged in${serverDevice ? ` with the token <b>${esc(serverDevice)}</b>` : ""}. Your boards are kept on the
          server and sync with your devices.</p>
        <p class="set-hint">The board folder and video conversion are set in the desktop app.
          Get the apps for your computers and phone: <a href="/downloads/" target="_blank" rel="noopener">${esc(location.origin)}/downloads/</a></p>
        <div class="set-cache"><span></span><button id="s-logout">Log out</button></div>
      </fieldset>
      ${adminFieldset("Server")}
      <fieldset data-tab="Server" data-find="ai mcp connector">
        <legend>Connect claude.ai</legend>
        <p class="set-hint">Open <a href="https://claude.ai/customize/connectors" target="_blank" rel="noopener">claude.ai/customize/connectors</a> → + Add → Add custom connector, with this address (sign-in: OAuth, automatic registration). Then approve it
          with a device token. Claude sees only the boards you share with AI (Boards → Share with AI).</p>
        <p class="set-cur"><code id="s-mcp-url">${esc(location.origin)}/mcp</code></p>
      </fieldset>
      <section class="dlg-buttons"><button class="default" data-x>Close</button></section>
    </div>`;
  const close = () => {
    unbind();
    shade.remove();
    win.remove();
  };
  win.querySelectorAll("[data-x]").forEach((b) => b.addEventListener("click", close));
  bindGrid(win);
  bindVoice(win);
  adminSection(win.querySelector<HTMLElement>("#s-admin")!);
  addTabs(win);
  const unbind = bindKeys(win);
  win.querySelector("#s-logout")!.addEventListener("click", async () => {
    await serverLogout();
    location.reload();
  });
  win.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") close();
  });
  shade.addEventListener("pointerdown", close);
  document.body.append(shade, win);
  win.querySelector<HTMLElement>("[role=tab][aria-selected=true]")!.focus();
}

/** `tab`: which one to open on (else the one used last). */
export async function openSettings(onSaved: (s: Settings) => void, tab?: string) {
  document.getElementById("settings")?.remove();
  if (onServer) return serverSettings();
  let s: Settings, info: CacheInfo, loc: Awaited<ReturnType<typeof api.getLocation>>, syncSt: SyncStatus;
  try {
    [s, info, loc, syncSt] = await Promise.all([api.getSettings(), api.videoInfo(), api.getLocation(), api.syncStatus()]);
  } catch (e) {
    return toast(String(e), "error");
  }
  const v = s.video;
  const gb = v.max_mb >= 1024 && v.max_mb % 1024 === 0;

  const shade = h("div", { class: "shade" });
  const win = h("div", { id: "settings", class: "window active pb-dialog wide", role: "dialog", "aria-label": "Settings" });
  win.innerHTML = `
    <div class="title-bar"><div class="title-bar-text">Settings</div>
      <div class="title-bar-controls"><button aria-label="Close" data-x></button></div></div>
    <div class="window-body has-space">
      ${gridFieldset()}
      ${voiceFieldset()}
      ${keysFieldset()}
      <fieldset data-tab="Sync" data-find="token address connect devices">
        <legend>Sync with your server</legend>
        <div id="s-sync"></div>
      </fieldset>
      ${syncSt.state === "off" ? "" : adminFieldset("Server")}
      <fieldset data-tab="Storage" data-find="location path directory save">
        <legend>Board folder</legend>
        <p class="set-hint">Where your boards are saved: one <code>board.json</code> per board plus its pictures. The app,
          the <code>pin</code> command and the MCP server for AI assistants all use this folder.</p>
        <p class="set-cur">Now: <code>${esc(loc.current)}</code>${loc.chosen ? "" : " (the default)"}</p>
        ${loc.env
          ? `<p class="set-ff missing">The RECOLO_DIR environment variable is set, so it decides the folder and this setting is ignored.</p>`
          : `<div class="field-row-stacked"><label for="s-loc">Use this folder instead</label>
              <input id="s-loc" value="${esc(loc.chosen ?? "")}" placeholder="${esc(loc.system)}"/></div>
            <div class="field-row"><input type="checkbox" id="s-loc-copy" checked/><label for="s-loc-copy">Copy my boards there (boards already there are kept)</label></div>
            <div class="set-cache"><span>Recolo restarts to switch folders.</span><button id="s-loc-set">Switch folder</button>${loc.chosen ? `<button id="s-loc-reset">Back to the default</button>` : ""}</div>`}
      </fieldset>
      <fieldset data-tab="Videos" data-find="codec mp4 webm convert transcode">
        <legend>Videos that can't play here</legend>
        <p class="set-hint">Many .mp4 files use codecs (H.264, AAC) the Linux app can't play. Recolo can convert
          them to WebM with <b>ffmpeg</b> and keep the copies in a cache.</p>
        <div class="field-row"><input type="checkbox" id="s-tc" ${v.transcode ? "checked" : ""}/><label for="s-tc">Convert them with ffmpeg</label></div>
        <p class="set-ff ${info.ffmpeg ? "ok" : "missing"}">${info.ffmpeg
          ? `✓ ${esc(info.ffmpeg)}`
          : `✗ ffmpeg wasn't found. Install it (Mint / Ubuntu: <code>sudo apt install ffmpeg</code>) or enter where it is below.`}</p>
        <div class="set-sub">
          <div class="field-row-stacked"><label for="s-when">When to convert</label>
            <select id="s-when">
              <option value="button" ${v.when === "button" ? "selected" : ""}>Only when I press "Convert"</option>
              <option value="play" ${v.when === "play" ? "selected" : ""}>When I play the video</option>
              <option value="background" ${v.when === "background" ? "selected" : ""}>Right away, in the background</option>
            </select></div>
          <div class="field-row"><label for="s-days">Keep a conversion</label>
            <input type="number" id="s-days" min="0" max="3650" value="${v.keep_days}"/><span>days after it was last played (0: forever)</span></div>
          <div class="field-row"><label for="s-size">Cache size up to</label>
            <input type="number" id="s-size" min="0" step="${gb ? "0.5" : "100"}" value="${gb ? v.max_mb / 1024 : v.max_mb}"/>
            <select id="s-unit" aria-label="Unit"><option ${gb ? "" : "selected"}>MB</option><option ${gb ? "selected" : ""}>GB</option></select>
            <span>(0: no limit; the least recently played go first)</span></div>
          <div class="field-row-stacked"><label for="s-dir">Cache folder</label>
            <input id="s-dir" value="${esc(v.cache_dir)}" placeholder="${esc(info.default_cache_dir)}"/></div>
          <div class="field-row-stacked"><label for="s-ff">ffmpeg program</label>
            <input id="s-ff" value="${esc(v.ffmpeg)}" placeholder="ffmpeg (found through PATH)"/></div>
          <div class="set-cache"><span id="s-usage"></span><button id="s-open">Open folder</button><button id="s-clear">Clear cache</button></div>
        </div>
      </fieldset>
      <section class="dlg-buttons"><button class="default" data-ok>Save</button><button data-x>Cancel</button></section>
    </div>`;
  const $ = <T extends HTMLElement>(id: string) => win.querySelector<T>(`#${id}`)!;
  const unwatch = syncSection($("s-sync"), syncSt);
  if (syncSt.state !== "off") adminSection($("s-admin"));
  bindGrid(win);
  bindVoice(win);
  if (android) {
    // Phones play what phones record, there's no ffmpeg to run, and apps keep their files in one place.
    win.querySelector("fieldset[data-tab=Storage]")!.remove();
    const videos = win.querySelector<HTMLElement>("fieldset[data-tab=Videos]")!;
    videos.removeAttribute("data-tab");
    videos.hidden = true;
  }
  addTabs(win, tab);
  const unbind = bindKeys(win);
  const usage = (i: CacheInfo) =>
    ($("s-usage").textContent = `${i.files} converted video${i.files === 1 ? "" : "s"}, ${size(i.bytes)} in ${i.cache_dir}`);
  usage(info);
  const sync = () => win.querySelector<HTMLElement>(".set-sub")!.classList.toggle("off", !$<HTMLInputElement>("s-tc").checked);
  sync();
  $("s-tc").addEventListener("change", sync);
  $("s-unit").addEventListener("change", () => {
    const n = $<HTMLInputElement>("s-size");
    const gbNow = $<HTMLSelectElement>("s-unit").value === "GB";
    n.value = String(gbNow ? Math.round((Number(n.value) / 1024) * 2) / 2 : Math.round(Number(n.value) * 1024));
    n.step = gbNow ? "0.5" : "100";
  });
  $("s-open").addEventListener("click", () => api.videoCacheOpen().catch((e) => toast(String(e), "error")));
  $("s-clear").addEventListener("click", async () => {
    try {
      const n = await api.videoCacheClear();
      toast(n ? `Removed ${n} converted video${n === 1 ? "" : "s"}` : "The cache was already empty");
      usage(await api.videoInfo());
    } catch (e) {
      toast(String(e), "error");
    }
  });

  const close = () => {
    unwatch();
    unbind();
    shade.remove();
    win.remove();
  };
  const switchTo = async (dir: string | null) => {
    if (dir !== null && !dir.trim()) return toast("Type the folder to use first", "error");
    const copy = win.querySelector<HTMLInputElement>("#s-loc-copy")?.checked ?? false;
    try {
      toast("Switching folders, Recolo restarts…");
      await api.setLocation(dir === null ? null : dir.trim(), copy);
    } catch (e) {
      toast(String(e), "error");
    }
  };
  win.querySelector("#s-loc-set")?.addEventListener("click", () => switchTo(win.querySelector<HTMLInputElement>("#s-loc")!.value));
  win.querySelector("#s-loc-reset")?.addEventListener("click", () => switchTo(null));
  const save = async () => {
    const amount = Math.max(0, Number($<HTMLInputElement>("s-size").value) || 0);
    const next: Settings = {
      ...s,
      video: {
        transcode: $<HTMLInputElement>("s-tc").checked,
        when: $<HTMLSelectElement>("s-when").value as Settings["video"]["when"],
        keep_days: Math.max(0, Math.round(Number($<HTMLInputElement>("s-days").value) || 0)),
        max_mb: Math.round($<HTMLSelectElement>("s-unit").value === "GB" ? amount * 1024 : amount),
        cache_dir: $<HTMLInputElement>("s-dir").value.trim(),
        ffmpeg: $<HTMLInputElement>("s-ff").value.trim(),
      },
    };
    try {
      await api.setSettings(next);
      close();
      onSaved(next);
      toast("Settings saved");
    } catch (e) {
      toast(String(e), "error");
    }
  };
  win.querySelectorAll("[data-x]").forEach((b) => b.addEventListener("click", close));
  win.querySelector("[data-ok]")!.addEventListener("click", save);
  win.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") close();
    if (e.key === "Enter" && !(e.target instanceof HTMLSelectElement) && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault();
      save();
    }
  });
  shade.addEventListener("pointerdown", close);
  document.body.append(shade, win);
  win.querySelector<HTMLElement>("[role=tab][aria-selected=true]")!.focus();
}
