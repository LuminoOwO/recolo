# Changelog

Versions: a release with bug fixes only raises the last number (0.2.0 → 0.2.1); new features or
bigger changes raise the middle one (0.2.x → 0.3.0). Each version's section here becomes the
text of its GitHub release.

## [0.27.0] - 2027-01-02

### Added
- **Claude and other AI apps can move and copy pins between boards** (new tools `move_to_board` and `copy_to_board`), one
  or several at once. What's in a folder or stuck to a card goes along, with pictures, files and the strings between them.
  Both boards must be shared with AI, and pins you protected stay where they are. They wait in the other board's From
  Claude tray unless you ask for a place; the originals of a move are in the trash of their old board.

## [0.26.0] - 2026-12-31

### Added
- **Update the server from the app:** Settings → Server → Updates shows whether a newer version is out, updates the server
  and says when it's back. Only for admin devices. The server's service file needs a few more lines for this once, see
  [docs/server.md](https://github.com/LuminoOwO/recolo/blob/main/docs/server.md#update-it-from-the-app).

## [0.25.1] - 2026-12-31

### Fixed
- **Zooming is smooth on phones**, also on big boards. The cork, and often all cards too, were drawn again for every step
  of a zoom, which phones couldn't keep up with.

## [0.25.0] - 2026-12-31

### Added
- **Homescreen widgets on Android** (hold the homescreen → Widgets → Recolo):
  - **Board:** a picture of a board, showing the part you last looked at. Tap it to open the board, + for a new note on it.
  - **One pin:** a note, checklist, link or picture. Boxes can be ticked right on the homescreen.
  - **Quick add:** a note, link, picture or alarm in one tap.
  - **Next up:** your next reminders and alarms.
- They work while Recolo is closed: a tick is saved at once and synced a few seconds later (offline: once the server can be
  reached again). As long as there is a Board or One pin widget, Recolo also syncs in the background, about every half hour.
- They follow the phone's light and dark mode, and can be resized.

## [0.24.0] - 2026-12-30

### Added
- **A new boards list** (Boards button, `B`), as an Explorer window: a tree with the sub-boards, every board in miniature,
  and a bar to make, open, rename, export, import and delete. Click a board to choose it, double-click (or tap Open) to
  open it; right-click or hold for its menu. Boards can be renamed, shared, exported and deleted without opening them.
- **Or as a start menu:** Settings → Board → Boards list. Shows the boards used last, one click opens a board, and it's
  ready to type a name.
- Both search the boards by name, and go on to search the pins.

### Fixed
- Links and files showed up as black boxes in the miniature on board pins.
- Phones: the search and the "From Claude" window no longer cover the top bar.

## [0.23.1] - 2026-12-30

### Fixed
- **Cards, strings and buttons no longer disappear on Android** when a big board is zoomed out and moved around. After
  zooming in and back out, every card kept the large drawing made for the closer view, until the phone's graphics
  memory ran out. The board now needs less than a third of that memory, and stays complete while zooming quickly.

## [0.23.0] - 2026-12-30

### Added
- **3D view:** press `3` (or + → 3D view) and the board hangs on a wall as a framed corkboard, with papers standing off
  the cork and strings running from pushpin to pushpin. Drag to turn it, Shift+drag to move, wheel or pinch to zoom.
  Click a pin to go to it on the board. It's for looking around: editing stays on the ordinary board.
- **3D look:** deeper shadows, curved paper and pushpins that stand out, on the ordinary board (Settings → Board).

## [0.22.0] - 2026-12-30

### Added
- **Voice commands:** "Remind me tomorrow at 8 to water the plants", "Wake me at 6:30", "Make a list of tent, torch and
  rope", "Add milk to shopping" (a note, folder or board of that name), "Open holidays", "Search for pancakes". The
  window shows what was understood, so it can be corrected first.
- **Settings → Voice:** when to ask where it goes, the language, and the words for each command (for other languages or
  your own way of saying it), with a line to try a sentence.
- **Android:** a "Voice note" tile for the quick settings; Recolo can be the phone's assistant (Android settings →
  Default apps → Digital assistant app); assistants that hand notes to a notes app can use Recolo.
- **Siri, Home Assistant and others:** your server takes notes at `/api/note`, with tokens that can do nothing else
  (Settings → Server, or `recolo-server token add <name> --notes-only`). How-to: `docs/voice.md`.

The note address needs the server on this version. Before going back to an older server, remove notes-only tokens: older
versions don't know the limit and would treat them as ordinary ones.

## [0.21.0] - 2026-12-30

### Added
- **Voice notes:** press `V` (or + → Voice note…) and speak. Then Recolo asks where it goes: which board, on the cork or
  in a folder. "Later" puts it in that board's tray.
- **Android:** the system's speech window turns it into text. Hold Recolo's icon → "Voice note" to speak without opening
  the board; Recolo asks where it goes the next time you open it.
- **Web page:** browsers with a speech service write along while you speak (the browser sends the sound to its maker for
  that); "Keep the sound instead" doesn't use it.
- **Computer apps:** these have no speech recognition, so the recording itself is pinned.
- **Sounds play on their card** (voice notes, MP3, OGG, WAV…): play, pause, and click the bar to jump.

### Changed
- The tray is called "Waiting" when nothing in it is from Claude.

### Fixed
- Dark theme: lists to choose from were almost unreadable in some windows.

## [0.20.0] - 2026-12-30

### Added
- **Look after your server from Settings → Server:** see its devices and when they were last used, make a token for a
  new device, remove a lost one, disconnect AI apps, change the largest file size, see the space used and look for new
  app versions. In the apps and on the web page.
- Only admins can, and nobody is one by itself. Once, on the server: `recolo-server token admin "laptop"` (in a
  container with `podman exec <name>` in front). Admins can only be removed on the server, too.

Needs the server on this version as well.

### Fixed
- Server: a token removed at the very moment it was used could come back.
- Servers and download links no longer go back to an older version when its build finishes late.

## [0.19.0] - 2026-12-30

### Added
- **YouTube videos play in Recolo:** press ▶ on a YouTube link (or double-click it) and the video plays over the board,
  from the time in the link. "Play here" and "Open in browser" are both in its menu. YouTube is only contacted by the
  player once you press play. On Android the player has a window of its own, with fullscreen.
- Settings → Board: "Play YouTube videos in Recolo instead of the browser".

In the Linux app YouTube stops videos after about a minute, because it doesn't trust the app's built-in browser engine.
So there they open in your browser as before, unless you switch the setting on; if a video is cut off, one click
continues it in the browser where it stopped.

### Fixed
- The round ▶ on videos no longer turns into a square under the mouse.

## [0.18.1] - 2026-12-30

### Fixed
- **Cards are the same size on every device.** Each system used its own font (Segoe UI, Noto Sans, Roboto…), so the
  same text wrapped differently and cards came out taller on one device than on another. Recolo now brings its own:
  Selawik, Microsoft's open font with the widths of Segoe UI. (Letters it doesn't have, like Cyrillic or emoji,
  still come from the system.)
- Android: the phone's text size setting no longer makes the cards on a board bigger, only menus and windows.

## [0.18.0] - 2026-12-30

### Added
- **Subpins:** small pins stuck to another pin. "Add a subpin" in a pin's menu (or M) starts one; Enter finishes it.
  They move, fold, copy and go along with their card.
- Any pin can be one, except folders: "Make it a subpin of…" in its menu, then click the card. Links, pictures, files,
  boards and alarms shrink to one line with a small picture or icon. Checkboxes, reminders and strings keep working.
- Drag a subpin onto another card to move it there, or onto the cork to make it a pin of its own again. Cards dropped
  on cards stay cards, so nothing sticks by accident.
- Command line: `--on` for `recolo add` and `recolo mv`, `recolo mv --off`. AI assistants can add subpins too; what you
  set for a card's AI access covers its subpins.

Older versions of Recolo show subpins as ordinary pins below their card, so update all devices.

### Fixed
- Undoing the move of a folder selects only the folder, not everything in it as well.

## [0.17.0] - 2026-12-30

### Added
- **Android: "Open in another app"** in the menu of pictures, videos and files kept in a board. The other app may
  read just that file.

### Changed
- Android: the ffmpeg settings are gone. Tested there: H.264, HEVC, VP9 and AV1 play without it, in MP4, MOV, MKV
  and WebM. For the few that don't (AVI, for example), the card offers to open the video in another app. The
  Storage settings are gone as well, because Android decides where apps keep their files.
- The web page no longer points to ffmpeg settings it doesn't have; it offers to save the video instead.

### Fixed
- Videos that play as sound only say so, instead of showing just a black picture.

## [0.16.0] - 2026-12-30

### Added
- **Reminders:** any pin can remind you, once or every day, weekday, week, month or year ("Remind me…" in its
  menu, or R). A badge on the pin says when. When it's time, a small window comes up with Done, In 10 min and
  Show, without getting in the way of what you're doing.
- **Alarms:** + → Alarm… puts an alarm clock on the cork, with its time in big digits and a switch.
- "Ring like an alarm until I react" works for both.
- **Android** shows real notifications, also while Recolo is closed and after a restart of the phone. Alarms ring
  through the alarm volume and show over the lock screen; after ten minutes they go quiet but stay visible.
  Recolo asks for permission to notify when there's a first reminder.
- On Linux a desktop notification appears when the window isn't in front; on Windows the taskbar button flashes.
- `recolo remind "Shop" "2027-01-31 08:00" --repeat weekly`, and AI assistants can set reminders on boards you share
  with them.

Times are local to each device. On computers Recolo has to be running to remind you; anything missed comes up at the
next start. A phone learns of a reminder set somewhere else when Recolo is next opened there. Update the server and
all your devices: older versions show an alarm as an empty note and lose reminders on pins they change.

## [0.15.0] - 2026-12-30

### Added
- **Boards on boards:** a pin can show another board in miniature. Open it with a double-click; the blue
  arrow at the top left (or U, or Android's back button) leads back. Tie strings to it like to any pin.
- **Sub-boards:** the new + button (or Ctrl+B) makes a board as a part of the one you're on. The boards
  list shows it below its board, and exporting a board takes its sub-boards along. "Make it a board of its
  own" in the pin's menu turns it into a normal board, and back.
- The same window links a board you already have.
- `recolo add board "Name"` (`--new` for a sub-board).

Removing the pin never deletes the board: it stays in the boards list. AI only learns of a board shown this
way if that board is shared with AI too. Update the server and all your devices: older versions show these
pins as links that lead nowhere.

### Changed
- The toolbar shows only icons on windows narrower than 1100 px, and its buttons are a little smaller on
  narrow phones, to make room for +.

### Fixed
- An AI assistant asking for a board by a part of its name was told the full name of a board that isn't
  shared with it.

## [0.14.0] - 2026-12-30

### Added
- **Export and import boards:** Boards → Export… saves a board with all its pictures and files as one
  `.recolo` file (Ctrl+E); Import… makes a new board from one (Ctrl+O). Dropping the file on the window
  works as well, and on Android so does sharing it to Recolo. Exports from the phone land in
  Download/Recolo.
- `recolo export` and `recolo import` do the same in the terminal.

The file is an ordinary zip with `board.json` and `assets/`, like a board's folder. The trash stays out of
it, and an imported board is not shared with AI until you say so. Files pinned by their path on a computer
stay just a path.

## [0.13.0] - 2026-12-30

### Added
- **Arrows:** strings with an arrowhead. They stay tied to their pins like strings do. Press A, or choose
  Arrow in the bar that shows while you tie strings, then pick two pins: the arrow points at the second.
- Any string can get an arrowhead later: click it, then Arrow (one end, the other, both, none).
- `recolo connect A B --arrow to`, and Claude can read and draw arrows as well.

### Changed
- While you tie strings, a small bar says what to click next and has a Done button, instead of a message
  that disappears.

Update the server and all your devices: older versions show arrows as plain strings.

## [0.12.0] - 2026-12-30

### Added
- **Links show a preview:** the title, a short description and the picture of the page, for example the
  product photo of an Amazon listing. New links load it by themselves; for links already on a board, use
  "Load a preview" in their menu (works on several at once). The picture is kept in the board, so it syncs
  and shows offline.
- **A picture of your own for a link:** "Choose a picture…" in its menu.
- Links have a description you can edit. Changing the address loads the preview of the new page.
- Claude can look at the preview picture of a link, like at other pictures.

Loading a preview asks the website once, like opening the page does. Switch it off in Settings → Board. On
the server's web page, the server loads the preview, and never from addresses in its own network.

## [0.11.0] - 2026-12-30

### Added
- **Your own keyboard shortcuts:** Settings → Shortcuts. Every command can get more keys, other keys or none.
  If a key is taken already, Recolo says by what and offers to move it. Tooltips, menus and the F1 list show
  the keys you chose. They are kept per device.

## [0.10.0] - 2026-12-30

### Added
- **Settings have tabs and a search.** Board, Sync, Storage and Videos each have their own page. Typing in
  the search box shows every matching setting from all of them and marks the lines that match (Ctrl+F jumps
  to it). The window opens on the tab you used last.

### Fixed
- Checkboxes with a long text no longer get squashed on phones.
- Greyed-out toolbar buttons no longer stand out with a bright border in dark mode.

## [0.9.0] - 2026-12-30

### Added
- **Undo and Redo buttons on touch screens**, for phones and tablets without Ctrl+Z and Ctrl+Y. They sit
  next to the grid button and are greyed out when there is nothing to undo or redo.

## [0.8.0] - 2026-12-30

### Added
- **One grid switch.** The new grid button (bottom right, or Ctrl+') turns the lines and snapping to them
  on and off together. Phones have the button too, above the bottom toolbar. Spacing stays in
  Settings → Board.
- **Folder edges snap to the grid** when you resize a folder. Hold Alt to size it freely.

### Changed
- **Snapping is off until you want it.** Pins no longer snap to each other by default; switch it on in
  Settings → Board. Anyone who had it on through the old default starts with it off as well.

## [0.7.2] - 2026-12-30

### Fixed
- **No more flickering while zooming, especially on Android.** Zooming out left strings, photos and
  whole notes undrawn, and when the fingers lifted almost the entire board went blank for a moment
  before it was drawn again. Now the picture stays complete the whole time and is swapped for the sharp
  one without a gap.
- **Pins in open folders no longer stay blurry after zooming in** (#16). Open folders blurred what's
  behind them, which put everything on top of them into separate pictures that weren't redrawn.

## [0.7.1] - 2026-12-30

### Fixed
- **Big files reach your other devices.** Files over 64 MB went up to the server, but the other
  devices refused to download them; and behind Cloudflare nothing over 100 MB got through at all. Files
  now travel in parts of 32 MB, go on where they stopped after an interruption, and no longer have to
  fit into the memory of the phone or server. Notes keep syncing while a video is on its way.
- **The file size limit is higher and can be changed:** 4 GB instead of 512 MB, or whatever
  `RECOLO_MAX_FILE_MB` says on the server (`0`: no limit).
- Videos on the server's web page can be skipped through without loading all of them first.

Update both the server and the apps for this.

## [0.7.0] - 2026-12-30

### New
- **Claude can look at the pictures on your boards.** Until now the connector only told it the file
  name. A new tool, `get_picture`, shows it an image pin's picture (large photos are scaled down and
  turned upright). The usual rules hold: hidden pins and boards that aren't shared with AI stay out of
  reach. With the claude.ai connector, update your `recolo-server` for this.

## [0.6.6] - 2026-12-30

### Fixed
- **The window frame no longer slides into the picture while you type.** Typing a long line in a
  note that reached past the edge of the screen pushed the whole view sideways, and a blue line (the
  frame's edge) stayed across the board. Now the board itself moves along, so you still see what you
  type and the frame stays where it belongs.
- **The top bar stays visible while the keyboard is open on Android** instead of sliding under the
  status bar.

## [0.6.5] - 2026-12-17

### Fixed
- **Checklist boxes on long items look right again.** When an item wrapped onto a second line, its
  box was squeezed thin and the tick floated above it. Boxes now keep their size and sit on the
  item's first line.

## [0.6.4] - 2026-12-16

### Fixed
- **The top bar and toolbars no longer flicker on Android.** While pinching, zooming or switching
  the theme, Android's WebView sometimes drew the bars as empty dark boxes for a frame or two. The
  slight blur behind the bars is turned off on touch screens, which caused it.

## [0.6.3] - 2026-12-13

### Fixed
- **The grid shows again.** Since 0.6.2 the cork covered the grid lines. The grid is now part of
  the board like the cork, so panning with the grid on no longer repaints the whole screen either.
- **Less of a hitch when a pinch zoom ends.** Making the board sharp again after zooming now draws
  it once instead of twice (on the Android test device the pause went from about 150 ms to
  50–70 ms on a busy board).

## [0.6.2] - 2026-12-12

### Fixed
- **Resizing a folder no longer makes its strings flicker.** Resizing now uses the same live
  string layer as dragging, so only the folder's own strings are redrawn while you pull.
- **Panning is much smoother on Android.** The cork texture now moves with the board instead of
  being repainted across the whole screen on every frame (on the test device the slowest tenth
  of frames went from about 44 ms to 26 ms).
- **Dragging folders is faster.** While they move, strings are drawn without the soft fade over
  text, and the fade comes back gently when you drop.
- **No more hitch at the start of a drag.** Starting a drag just hides the strings that move
  instead of redrawing all of them.

## [0.6.1] - 2026-12-12

### Fixed
- **Dragging is smooth again, especially on Android.** While pins are dragged, only the strings
  tied to them are drawn again (in their own layer); the other strings stay untouched, and cards
  move on the graphics chip instead of being laid out again. Moves are handled once per frame.
  On the Android test device a drag went from about 15 to 50–60 frames per second.
- **Strings (and sometimes cards) no longer flicker or vanish for a moment while dragging.** Every
  move used to redraw the whole string layer, and the phone showed half-drawn frames.
- Panning and pinching update the board once per frame, and the view is saved a moment after it
  stops instead of on every move.

## [0.6.0] - 2026-12-12

### New
- **Search all boards:** Ctrl+F, / or the magnifier at the top. Finds notes, titles, links and
  file names on every board (this board's hits first); Enter or a click opens the board and
  shows the pin, even inside a folded folder or the From Claude tray.
- **Share to Recolo on Android:** links, text, pictures, videos and other files from any app's
  share menu land on the open board, each in a free spot. Links get the shared page's title.
- **Download media and files:** "Save a copy…" in a picture's or file's menu (or Ctrl+S). The
  desktop app asks where; Android saves to Download/Recolo; the web page downloads it.
- **Files can be copied into a board:** on Android and on the web page the File button opens the
  system's file picker and copies the files into the board, so they sync to your other devices.
  Videos become video cards, pictures picture cards.
- **Desktop: real file dialogs.** The File button opens the system's dialog to pin files; the
  cork's menu adds "Folder on this computer…" and "Copy files into the board…". (No dialog
  available? Typing a path still works.)

### Changed
- The server keeps any kind of file now (up to 512 MB). Files that aren't pictures or media are
  always downloaded, never shown in the page.

## [0.5.1] - 2026-12-11

### Changed
- **The trash can is a desktop-style icon now:** a see-through bin standing in the bottom-left
  corner of the cork (on phones just above the toolbar), labelled "Trash". The last thing removed
  lies in it (a note, a link, a picture, a folder…) and drops in when you remove something. Drag
  pins onto it to remove them; click it (or T) for the history.

## [0.5.0] - 2026-12-11

### New
- **Trash can** in the bottom-left corner (on phones in the top bar): everything removed lands in
  the board's trash first, from the app, `recolo rm`, Claude or another device. Drag pins onto the
  can to remove them; the badge counts what's inside.
- **Deletion history:** click the can (or press T) for the list of removals, newest first, with
  when and where they were removed. "Put back" restores them where they were (strings and a
  folder's contents too); "Delete" and "Empty trash" ask once more. Removals stay 30 days and sync
  between devices. Undo also takes a removal back out of the trash. AI assistants never see it.
- **Keyboard shortcuts for (nearly) everything:** K link, P picture, O file, G folder, S string
  mode, C next pushpin colour, T trash, B boards, I From Claude tray, D light/dark, Ctrl+, settings,
  F2 with nothing selected renames the board, Shift+F10 / Menu key opens the menu, Ctrl+1 100%,
  Ctrl+' grid on/off, Ctrl+PgDn / PgUp next / previous board. All in the F1 list.
- **Hold-to-select can be turned off** for the mouse (Settings → Board → "Hold the mouse on the
  cork, then drag, to select"); touch screens keep it.

## [0.4.0] - 2026-12-11

### New
- **Pins snap to each other** while dragging: edges and centres line up with the cards nearby, and
  next to a card a pin settles with an even gap (20). Thin blue guide lines show what it lines up
  with. Several selected pins snap as one block; inside an open folder only to the pins in it.
  Hold Alt to place freely. On by default; Settings → Board → "Snap pins to each other". When a
  pin is near, this wins over the grid.

## [0.3.1] - 2026-12-10

### Changed
- **Strings fade only near text now**, gradually (a soft, blurred edge around each line of text)
  instead of being faint across whole cards. It can be turned off: Settings → Board → "Fade
  strings where they cross text" (on by default, per device).
- Settings: "Board grid" is now "Board" (grid and string fading together).

## [0.3.0] - 2026-12-10

### New
- **Ctrl+V at the mouse:** pasted text, links, paths and pictures land where the mouse points, and
  into an open folder when it points at one (without a mouse: in the middle, as before).
- **Click a pushpin to tie a string:** click or tap the pushpin, then the pin to tie it to; ends by
  itself (Esc or a click on the cork cancels). Dragging pushpin to pushpin still works.
- **Select by holding:** hold the mouse or a finger on empty cork for a moment, then drag: a
  selection box (on phones a long press without moving still opens the menu).
- **Board grid** (Settings → Board grid): snap pins to a grid while dragging (Alt: free), show the
  grid, three spacings. Per device.
- **Strings over text are faint:** with strings on top, a string is drawn faint where it crosses a
  card, so the text stays readable.
- **Folder preview:** a folded folder shows what's inside: an icon per kind with how many (notes,
  links, pictures, videos, files, folders), written out on hover.
- **Keyboard shortcuts with search:** F1 (or the new ? button) opens the list; type to filter it.
- **Picture file names** (pictures without a title) are small and grey, right under the photo.

## [0.2.0] - 2026-12-10

**Pinboard is now called Recolo** (Latin *recolere*: to go over again, to call to mind).

### New
- **Your own server** (`recolo-server`, a Podman/Docker container): keeps all boards and syncs the
  desktop and Android apps (Settings → Sync with your server), also after being offline; any
  browser can open the boards as a web page; one token per device.
- **claude.ai connector:** add `https://<your server>/mcp` as a custom connector (OAuth), so
  Claude on the web, the phone and the desktop app can use the boards you share with AI.
- **Apps to download from your own server** at `/downloads/` (fast at home).
- **Pause GIFs:** animated GIFs get a pause/play button on the board and in the picture viewer.
- Pins inside a folder that waits in the From Claude tray now wait with it.
- Pictures that haven't arrived yet show a placeholder and appear by themselves.
- Phones: theme, settings and the From Claude tray sit in the top bar; the AI button moved into
  the Boards panel.
- Android: the desktop icon and a permanent signing key (later versions install over this one).
- Smaller Linux packages (xz: the .deb went from 139 to 103 MB).

### Fixed
- Toolbar buttons (e.g. String) looked pressed after use until something else was clicked.
- Phone toolbar buttons had different sizes; now all are the same square.
- Zooming on Android could break until a restart (a finger lifted during a system gesture was
  never forgotten).
- String labels sat on top of cards; they now use the space between them.
- Board contents in open folders stayed blurry after zooming in (re-drawn when zooming stops).
- Big photos from the phone didn't always reach the server; cut-off uploads are refused and sent again.
- A removed device token kept working until the server restarted.

### Upgrading from Pinboard
- Linux: `sudo apt install ./recolo_0.2.0_amd64.deb` replaces the old package; boards, settings
  and the sync connection are taken over on the first start.
- Android: a new app id, so uninstall Pinboard once, install Recolo and connect sync again.
- Server: the image is `ghcr.io/luminoowo/recolo-server:latest` (the old name still works for now).

## [0.1.0] - 2026-12-04

First version (as "Pinboard"): the cork board with notes, links, pictures, files, folders and
strings, undo/redo, the `pin` command and the MCP server for AI assistants.
