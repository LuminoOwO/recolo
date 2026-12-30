// Small inline icons in the Windows 7 manner (glossy, a little 3D).

export const icons = {
  folder: `<svg viewBox="0 0 64 52" aria-hidden="true"><defs>
<linearGradient id="fb" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f7d36b"/><stop offset="1" stop-color="#d99a1e"/></linearGradient>
<linearGradient id="ff" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffe9a3"/><stop offset=".5" stop-color="#f9cf58"/><stop offset=".52" stop-color="#f0bb36"/><stop offset="1" stop-color="#f6cd5a"/></linearGradient></defs>
<path d="M2 8a4 4 0 0 1 4-4h16l5 5h31a4 4 0 0 1 4 4v33a4 4 0 0 1-4 4H6a4 4 0 0 1-4-4z" fill="url(#fb)" stroke="#b07a12"/>
<rect x="7" y="11" width="48" height="26" fill="#fff" stroke="#c9c9c9" transform="rotate(-3 31 24)"/>
<rect x="9" y="14" width="46" height="24" fill="#f4f7fb" stroke="#d0d6de" transform="rotate(2 31 26)"/>
<path d="M2 20a4 4 0 0 1 4-4h52a4 4 0 0 1 4 4v26a4 4 0 0 1-4 4H6a4 4 0 0 1-4-4z" fill="url(#ff)" stroke="#c48a14"/>
<path d="M4 20a3 3 0 0 1 3-3h50a3 3 0 0 1 3 3v9H4z" fill="#fff" opacity=".35"/></svg>`,
  doc: `<svg viewBox="0 0 40 48" aria-hidden="true"><path d="M3 2h24l10 10v34H3z" fill="#fff" stroke="#8a97a8"/><path d="M27 2v10h10" fill="#e8eef5" stroke="#8a97a8"/>
<rect x="8" y="18" width="22" height="2" fill="#4a90d9"/><rect x="8" y="24" width="22" height="2" fill="#9db7d3"/><rect x="8" y="30" width="22" height="2" fill="#9db7d3"/><rect x="8" y="36" width="15" height="2" fill="#9db7d3"/></svg>`,
  globe: `<svg viewBox="0 0 24 24" aria-hidden="true"><defs><radialGradient id="gl" cx=".35" cy=".3" r=".8"><stop offset="0" stop-color="#d8f3ff"/><stop offset=".6" stop-color="#3fa2e8"/><stop offset="1" stop-color="#1b5fa8"/></radialGradient></defs>
<circle cx="12" cy="12" r="10" fill="url(#gl)" stroke="#1b5fa8"/><path d="M5 9c3 1 4-2 6-1s0 4 2 5 4-1 5 1-1 4-3 5M9 3c0 2 2 2 2 4M17 5c-1 1-3 1-3 3" fill="none" stroke="#5cc95a" stroke-width="1.6" stroke-linecap="round"/>
<ellipse cx="10" cy="7" rx="6" ry="3" fill="#fff" opacity=".3"/></svg>`,
  plus: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 3.5v13M3.5 10h13" stroke="#fff" stroke-width="5" stroke-linecap="round" opacity=".7"/><path d="M10 3.5v13M3.5 10h13" stroke="#2a7a1e" stroke-width="3" stroke-linecap="round"/></svg>`,
  back: `<svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="8" fill="#3f97e0" stroke="#1d5c96"/><path d="M10.5 5.8 6.3 10l4.2 4.2M6.8 10h7" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  boards: `<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="1.5" y="3" width="11" height="9" rx="1" fill="#d9a35f" stroke="#8a5a2b"/><rect x="6.5" y="7" width="11" height="9" rx="1" fill="#e5b77a" stroke="#8a5a2b"/><circle cx="12" cy="9.5" r="1.8" fill="#e0352a"/><circle cx="6" cy="5.5" r="1.6" fill="#1f8fe6"/></svg>`,
  note: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M3 2h14v12l-4 4H3z" fill="#fff29a" stroke="#b89b20"/><path d="M13 18v-4h4" fill="#e9d468" stroke="#b89b20"/><path d="M6 7h8M6 10h8M6 13h5" stroke="#9c8a3a"/></svg>`,
  link: `<svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="8" fill="#5bb3f0" stroke="#1b5fa8"/><path d="M4 8c3 1 3-2 5-1s0 3 2 4 3 0 4 1M8 3c0 2 2 1 2 3" fill="none" stroke="#5cc95a" stroke-width="1.5"/></svg>`,
  image: `<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="2" y="3" width="16" height="14" rx="1" fill="#fff" stroke="#7a8794"/><rect x="4" y="5" width="12" height="8" fill="#8fd0f5"/><path d="M4 13l4-4 3 3 2-2 3 3z" fill="#5aa64a"/></svg>`,
  video: `<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="2" y="4" width="16" height="12" rx="2" fill="#5b7896" stroke="#2c4157"/><path d="M8 7.5v5l4.5-2.5z" fill="#fff"/></svg>`,
  search: `<svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="8.5" cy="8.5" r="5.5" fill="#dff1ff" fill-opacity=".7" stroke="#3a5f87" stroke-width="1.8"/><path d="M6 6.5a3 3 0 0 1 3-2" stroke="#fff" stroke-width="1.2" fill="none" stroke-linecap="round"/><path d="M12.6 12.6l4.6 4.6" stroke="#3a5f87" stroke-width="2.8" stroke-linecap="round"/></svg>`,
  file: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 1.5h8l4 4v13H4z" fill="#fff" stroke="#7a8794"/><path d="M12 1.5v4h4" fill="#e8eef5" stroke="#7a8794"/><path d="M6.5 9h7M6.5 12h7M6.5 15h5" stroke="#4a90d9"/></svg>`,
  dir: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M1.5 4.5a1 1 0 0 1 1-1h5l1.5 1.5h8.5a1 1 0 0 1 1 1V16a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1z" fill="#f0bb36" stroke="#b07a12"/><path d="M1.5 7.5h17V16a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1z" fill="#f9d670" stroke="#b07a12"/></svg>`,
  newFolder: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M1.5 4.5a1 1 0 0 1 1-1h5l1.5 1.5h8.5a1 1 0 0 1 1 1V16a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1z" fill="#f0bb36" stroke="#b07a12"/><path d="M1.5 7.5h17V16a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1z" fill="#f9d670" stroke="#b07a12"/><path d="M10 9v6M7 12h6" stroke="#2a7a1e" stroke-width="2"/></svg>`,
  string: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 6q6 10 12 2" fill="none" stroke="#c62828" stroke-width="1.8"/><circle cx="4" cy="6" r="2.6" fill="#e0352a"/><circle cx="16" cy="8" r="2.6" fill="#1f8fe6"/></svg>`,
  arrow: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M2.5 6q5 8 10 5.5" fill="none" stroke="#c62828" stroke-width="2"/><path d="M18 9.5l-7.5-1.800 1.500 7z" fill="#e0352a" stroke="#a51d15" stroke-linejoin="round"/></svg>`,
  claude: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 1.5l1.6 5.2 5.4-.9-4 3.8 3 4.6-5.1-1.9L10 18.5l-.9-6.2-5.1 1.9 3-4.6-4-3.8 5.4.9z" fill="#d97757" stroke="#a5492b" stroke-width=".6"/></svg>`,
  sun: `<svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="4.2" fill="#ffd54f" stroke="#c98a00"/><g stroke="#c98a00" stroke-width="1.6" stroke-linecap="round"><path d="M10 1.5v2.2M10 16.3v2.2M1.5 10h2.2M16.3 10h2.2M4 4l1.5 1.5M14.5 14.5L16 16M4 16l1.5-1.5M14.5 5.5L16 4"/></g></svg>`,
  moon: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M13.5 2.5a7.5 7.5 0 1 0 4 12.2A6.2 6.2 0 0 1 13.5 2.5z" fill="#cfd8ff" stroke="#5a64a8"/></svg>`,
  // Strings over / under a card, and hidden (our own simple drawings).
  stringsTop: `<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="5" y="4" width="10" height="12" rx="1" fill="#fff6c8" stroke="#8a7a3a"/><path d="M2 15Q10 4 18 9" fill="none" stroke="#c62828" stroke-width="2"/></svg>`,
  stringsBehind: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M2 15Q10 4 18 9" fill="none" stroke="#c62828" stroke-width="2"/><rect x="5" y="4" width="10" height="12" rx="1" fill="#fff6c8" stroke="#8a7a3a"/></svg>`,
  stringsHidden: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M2 15Q10 4 18 9" fill="none" stroke="#c62828" stroke-width="2" stroke-dasharray="2 2.5" opacity=".55"/><path d="M4 4l12 12" stroke="#555" stroke-width="1.8" stroke-linecap="round"/></svg>`,
  gear: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M8.6 1.5h2.8l.4 2.3 1.6.7 1.9-1.4 2 2-1.4 1.9.7 1.6 2.3.4v2.8l-2.3.4-.7 1.6 1.4 1.9-2 2-1.9-1.4-1.6.7-.4 2.3H8.6l-.4-2.3-1.6-.7-1.9 1.4-2-2 1.4-1.9-.7-1.6-2.3-.4V8.6l2.3-.4.7-1.6-1.4-1.9 2-2 1.9 1.4 1.6-.7z" fill="#b9c6d4" stroke="#4b5d70" stroke-width=".9" stroke-linejoin="round"/><circle cx="10" cy="10" r="3" fill="#f4f7fa" stroke="#4b5d70"/></svg>`,
  // AI access badges and the share switch (our own simple drawings).
  lock: `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 7V5a3 3 0 0 1 6 0v2" fill="none" stroke="#5b4a1c" stroke-width="1.6"/><rect x="3" y="7" width="10" height="7.5" rx="1.5" fill="#f1c84b" stroke="#8a6d16"/><circle cx="8" cy="10.6" r="1.2" fill="#6b5310"/></svg>`,
  eyeOff: `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M1.5 8s2.4-4.5 6.5-4.5S14.5 8 14.5 8s-2.4 4.5-6.5 4.5S1.5 8 1.5 8z" fill="#e8eef5" stroke="#4b5d70"/><circle cx="8" cy="8" r="2.2" fill="#4b5d70"/><path d="M2.5 13.5l11-11" stroke="#b3261e" stroke-width="1.8" stroke-linecap="round"/></svg>`,
  ai: `<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="3.5" y="6" width="13" height="10" rx="3" fill="#cfe3f7" stroke="#2b5f8f"/><circle cx="8" cy="11" r="1.4" fill="#2b5f8f"/><circle cx="12" cy="11" r="1.4" fill="#2b5f8f"/><path d="M10 6V3.2" stroke="#2b5f8f" stroke-width="1.4"/><circle cx="10" cy="2.6" r="1.2" fill="#d97757"/></svg>`,
  undo: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M7.5 3L2.5 8l5 5V10h4a3 3 0 0 1 0 6H8v2h3.5a5 5 0 0 0 0-11h-4z" fill="#5bb3f0" stroke="#1b5fa8" stroke-linejoin="round"/></svg>`,
  redo: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M12.5 3l5 5-5 5V10h-4a3 3 0 0 0 0 6H12v2H8.5a5 5 0 0 1 0-11h4z" fill="#5bb3f0" stroke="#1b5fa8" stroke-linejoin="round"/></svg>`,
  grid: `<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="2.5" y="2.5" width="15" height="15" rx="1.5" fill="#eaf4fd" stroke="#2b5f8f" stroke-width="1.4"/><path d="M7.5 2.5v15M12.5 2.5v15M2.5 7.5h15M2.5 12.5h15" stroke="#4a90d9" stroke-width="1.2"/></svg>`,
  fit: `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M3 7V3h4M13 3h4v4M17 13v4h-4M7 17H3v-4" fill="none" stroke="#2b5f8f" stroke-width="1.8"/></svg>`,
};
