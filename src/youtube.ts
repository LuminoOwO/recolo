// YouTube links: which video an address means, and the page its player is loaded from.
// The player itself opens in viewer.ts (openTube), on Android in a window of its own (Tube.kt).

const HOSTS = /^(www\.|m\.|music\.)?(youtube\.com|youtube-nocookie\.com)$/;

export interface Tube {
  id: string;
  /** Second to start at. */
  start: number;
}

/** The video a link leads to, or null (other pages, channels, playlists). */
export function youtube(url?: string): Tube | null {
  let u: URL;
  try {
    u = new URL(url ?? "");
  } catch {
    return null;
  }
  if (!/^https?:$/.test(u.protocol)) return null;
  const host = u.hostname.toLowerCase(), path = u.pathname.split("/");
  const id = host === "youtu.be" ? path[1]
    : !HOSTS.test(host) ? null
    : path[1] === "watch" ? u.searchParams.get("v")
    : ["shorts", "live", "embed", "v"].includes(path[1]) ? path[2] : null;
  if (!id || !/^[\w-]{11}$/.test(id)) return null;
  return { id, start: seconds(u.searchParams.get("t") ?? u.searchParams.get("start") ?? "") };
}

/** "90", "90s" or "1h2m3s" in seconds. */
function seconds(t: string): number {
  const m = /^(?:(\d{1,3})h)?(?:(\d{1,5})m)?(?:(\d{1,7})s?)?$/.exec(t);
  return m ? Number(m[1] ?? 0) * 3600 + Number(m[2] ?? 0) * 60 + Number(m[3] ?? 0) : 0;
}

/** YouTube's player for a video (the variant that sets no cookies before it plays). It reports to
 * the page around it how far it is (enablejsapi). */
export const playerUrl = (t: Tube) => `https://www.youtube-nocookie.com/embed/${t.id}?autoplay=1&playsinline=1&rel=0&enablejsapi=1&origin=${encodeURIComponent(location.origin)}${t.start ? `&start=${t.start}` : ""}`;

/** The Linux app: YouTube doesn't trust its engine (Chromium built into an app, without the usual
 * browser's marks) and ends videos after about a minute. So they open in the browser there, unless
 * switched on in the settings. */
export const cutsOff = "__TAURI_INTERNALS__" in window && /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
