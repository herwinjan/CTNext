# What is new in CTnext

What changed per version, in short.

## 0.52 — December 2026

- A trial for Premiere 27's Color mode (0.52.8): ten new controls for the "Premiere"
  action (contrast, exposure, temperature, balance, saturation, the three shifts,
  texture, sharpness). Premiere gives a panel nothing of that mode, so CTnext holds the
  control's key and moves the pointer, as by hand. Only in Color mode: in Premiere's
  other modes the same keys do something else. Made without a Premiere to try it on;
  a first user reports it works. Larger steps and the pointer stays near where you
  left it (0.52.9).
- An original profile brings along the looks you made in the original software's own
  editor: each key and dial gets its colour, its drawing and the text you typed
  (0.52.6). Take the profile over again to get them. A picture with a black ground no
  longer sits in a black box on a coloured key: the key's colour shows around it, in
  full under a picture that fills the key ("Icon only", 0.52.7).
- Premiere Pro: the shuttle dial of an original profile works (each step plays faster,
  or the other way), and so do "Step 1" and "Step 5". A second tap on the chosen area
  of the wheel's screen stops the shuttle, or plays and pauses for the jog dial (0.52.6).
- The later Loupedeck CT (its back says V3.00) showed only the wheel's screen: its keys
  kept the picture of the software that ran before. CTnext now recognises it and uses
  its one large screen by itself (0.52.3). The log says at connecting which console it
  is and how its screens are addressed.
- Premiere Pro: the jog dial of an original profile works (0.52.3): turning steps a
  frame back or forward. For a profile taken over before, choose
  File → "Connect Premiere Pro…" once more.
- Many more keys of an original editing profile get a symbol by their name ("Select
  All", "Toggle Target Video 1", "Clip Fit To Frame"…). A Premiere profile taken over
  before gets them through File → "Connect Premiere Pro…". The log says when a dial
  took a second or more in Premiere (0.52.4; the panel is new: install it again).
- Premiere Pro (0.52.1): the wheel's screen shows what a setting became ("Scale", "103"),
  and the crop dials also work on a clip without the Crop effect (Premiere 27 has the
  four sides in Motion). Install the panel again (File → "Connect Premiere Pro…").
- A profile can stay on during a call ("Stay on during a call"): while its app uses a
  microphone, the console keeps it, whichever app is in front (macOS 14 and later).
- A new step for "Several actions": back to the app that was in front at the press.
- A ready-made profile for Microsoft Teams (the + under the profiles, "Ready-made for"): microphone, camera,
  raise hand, leave, share screen, answer, decline, admit from the lobby, and a chat page, each key with
  its own symbol. It stays on during a call; its keys bring Teams forward and, for the
  call itself, take you back to the app you were in.
- Premiere Pro's panel reworked after comparing it with Adobe's sample and other
  panels: it reads a clip's effects the way Premiere expects, no longer mistakes every
  setting for a keyframed one, finds selected clips more reliably, and Lumetri's basic
  sliders reach their full range. "Report for CTnext" starts with what Premiere gives
  of the selection, and the log now shows each dial that worked and, for an error of
  Premiere itself, what the panel was doing. Install the panel again (File →
  "Connect Premiere Pro…").

## 0.51 — December 2026

- Premiere Pro's dials: the dials of an original Premiere profile that change a clip
  (position, scale, opacity, crop and about twenty Lumetri sliders, each reset by a press)
  work through CTnext's own panel in Premiere: File → "Connect Premiere Pro…". A test
  version: made without a Premiere to try it on.
- Swiping over the wheel's screen: also with your own wheel pages, from the plain wheel
  through each wheel page in turn; the dots show where you are. A swipe counts as soon as
  the finger has gone far enough, a short flick too, and the touches the console sometimes
  makes up by itself near the rim no longer spoil a swipe or tap something.
- A WHEEL list in the main window, like the pages: the wheel's screens in swipe order, to
  show, move (drag, ↑ ↓), duplicate, add, rename and delete them.
- A two-finger tap counts only when both fingers stay still: circling over the wheel's
  screen no longer jumps back to the page's wheel.
- Profile settings warn when another profile is for the same app: only the higher one in
  the list is chosen by itself.
- The date of the next full or new moon on the wheel's info screen is no longer covered
  by the page dot.

## 0.50 — December 2026

- The Fn button can work for the Mac and the console (as before), for the console only
  (its Fn page and the Fn actions of keys and knobs; the Mac sees no Fn), or for the Mac
  only (the Mac's Fn key; the console stays as it is): Action → "Works for".
- Pause and resume (Media control): one press pauses what plays, on the Mac (YouTube in a
  browser, Music, Spotify…) and on the page's Bang & Olufsen device and Music Assistant
  player, and lights the button; the next press plays exactly that again, and nothing that
  was not playing. Plug-ins can take part (`"pauses": true`, the `hush` message).
- Two fingers on the wheel's screen: a quick tap with two fingers takes the big wheel back
  to the page's own wheel, or does what you choose per wheel page ("Tapped with two
  fingers"); two fingers never make a swipe or a tap by mistake any more. A new action,
  "Back to the page's wheel", does the same from any key or button.
- Safety, from an outside review: an imported Lightroom profile stays within the limits
  of any profile; what an AI agent asks you to approve can hide nothing (no line breaks,
  invisible or direction characters), and its macros wait at most 10 minutes together;
  allowing a plug-in the network now says it could also reach services on this Mac.

## 0.49 — December 2026

- Numbers large: a key with a plug-in's number (a temperature, a meter) shows it large,
  with its name small above it. Per key you choose how a value shows (Appearance →
  Value): large, name and value the same size, only the value, picture and value, or
  with a graph.
- Graphs: a key can show its value with a small graph of the last 15 minutes, hour or
  day, for a plug-in's number and for the Mac's processor, graphics, memory and battery.
  Graphs keep measuring on every page, also while not shown, so a page of graphs behind
  Fn is full when you open it. Home Assistant hands over the last day, so its graphs are
  full at once. The memory's graph has its pressure bar, the battery's a sign of
  charging, plugged in or on battery.
- Red past a limit: a key turns red while its number is above or below what you set
  (carbon monoxide above 50, a battery below 20); in a graph, that part of the line too.
- Values and graphs also on a key over several keys (2 × 2, say).
- Styles everywhere: the clock, date and meter keys take the style chosen; a black key
  shows the other styles and accents in grey (Dark stays black).
- Home Assistant names keys without the device's name its other items share ("Power
  phase 1" instead of "HW-p1meter Power phase 1").
- Plug-ins can send what a number was before (`history` with a face), for a key's graph.

## 0.48 — December 2026

- An Fn page: while you hold Fn, the console shows a page of the profile (your meters,
  say), with its keys and knobs working; let go, and you are back. Any other round or
  square button can do the same ("Show a page while held").
- A touch key can have up to 8 states, each with its own name, picture and action.
- Knobs can have their own actions while Fn is held; the knob's screen shows them.
- The console after sleep (#8): it stays dark while the Mac sleeps, and after waking,
  however short the sleep, it is connected afresh at once and lights up as soon as the
  screen is on.
- Fixes: a wheel screen that stayed black now and then comes back by itself (#9); a new
  profile renamed before its app was chosen kept its place (#3); a Music Assistant cover
  missing after waking comes back within seconds.

## 0.47 — December 2026

- New actions: a stopwatch on a touch key; switching the sound output (its key is lit
  while in use) and playing a sound file; opening a file or folder (a document, a
  virtual machine); "Open app" can only bring a running app to the front.
- Meters of the Mac on a touch key or beside a knob: processor and graphics load, memory
  with its pressure, the battery (charging or not, plugged in or not).
- A plug-in for OBS Studio: record, stream, scenes, mute an audio source, virtual
  camera, replay buffer; the keys show what is going on.
- Premiere Pro commands of an imported profile press your own Premiere shortcuts, read
  from its shortcut file (#2).
- A key's tile letters break at a slash, dash, & or +, and can be your own (#7).
- A plug-in the profiles use that cannot work now is shown at the top of the window; a
  Control-click opens the menus as a right-click does; actions that only show on a touch
  key are greyed out elsewhere.

## 0.46 — December 2026

A version of fixes, from an outside review of the code; most of it you would never see.

- Sturdier: renaming a page while the list changes, files read with a size limit,
  macros inside macros kept shallow, plug-in messages and long lists within bounds.
- What an AI agent changed while the window was closed can be undone with ⌘Z; a refused
  request is not asked again at once.
- Right-click menus for profiles, pages, workspaces and knob pages; Finder in the list
  of apps; "Empty profile" makes one with an empty page (#6); the edit panel keeps its
  size between its tabs; Try presses a shortcut in the app you were in.

## 0.45 — December 2026

- Final Cut Pro 13: the colour board, curves and wheels, and effects and transitions
  work again; "Volume" is a Final Cut Pro control, with Modify → Adjust Volume for a
  button.
- Lightroom Classic: the Library's Quick Develop dials step there, the Defringe dials
  move 1 per click, and develop presets can be chosen for a key.
- New actions: a mouse click, a clipboard key that shows and pastes what you copied, the
  Mac screen's brightness, showing CTnext's window; a touch key can have two states.
- Knob pages of their own in any profile, and workspaces, can be added and edited; a knob
  can have a small text of its own; each profile comes back on the page you left it on.
- The console goes dark while the Mac is locked or asleep.
- Imported profiles pick up what CTnext knows now; a macro that types or clicks is asked
  about first.

## 0.44 — December 2026

- CTnext tells you when a newer version is out (once a day it asks GitHub for the newest
  version number; it sends nothing about you and installs nothing; switch it off in
  Settings → General).
- Lightroom Classic: the round buttons of an imported profile switch to Library or
  Develop as in the original; the brush and gradients work in Lightroom 11 and later; the
  dot on the wheel's ring shows where the slider stands, with marks for its ends and zero.
- The wheel's screen: slide a finger through a list of sliders like a scroll wheel, swipe
  back to the wheel page you came from, and quick taps count.
- Smooth scrolling, as with a trackpad.
- Safety fixes from outside reviews.

## 0.43 — December 2026

- The pictures you put on keys in the original software come over with an imported
  profile.
- A key without a picture shows its name only (the letter tile is a setting); the arrows
  around the console go through all pages; clearer names on keys and side screens.

## 0.42 — December 2026

- Final Cut Pro, far beyond shortcuts: colour wheels, colour board, curves and Color
  Adjustments on a dial, a colour wheel on the wheel's screen, a clip's opacity, scale,
  rotation and position, effects and transitions on a key, and a shortcut set in which
  the commands without a key have one.
- DaVinci Resolve: its colour controls on a dial or the wheel, and jog, shuttle and
  scroll on the wheel of an imported profile.
- An imported original profile is laid out as the original showed it (Home page,
  workspaces), and its keys get symbols by their name.
- Shortcuts are pressed as the keyboard in use has them (German, French…).
- An original Capture One profile works with the shortcut set the original software made.

## 0.41 — November 2026

- An AI agent can set up your console: CTnext has an MCP server built in. It is off until
  you turn it on in Settings; actions that start something are shown to you first, and
  every change can be undone.
- Original profiles of other apps than Lightroom Classic can be imported (pages,
  shortcuts and macros; for Final Cut Pro most of its commands).
- The Loupedeck Live and the Razer Stream Controller, as a test version.

## 0.40 — November 2026

- First public version: readme, MIT licence, a disk image to install from; also for Intel
  Macs.
- English, Dutch and German; Lightroom's menu item follows Lightroom's language.

## 0.34

- AI agents plug-in: a key that shows which coding agent is working, done or waiting for
  you, with a colour for each (blue, green, red).
- Plug-ins can give a key a meaning ("good", "alert", "busy"); CTnext picks the colours.
- Fixed: after hours of running the window opened slowly and memory kept growing.

## 0.33

- Search in long lists in the Inspector (for example all items of Home Assistant).
- The menu bar icon has a name, so menu bar tools remember where you put it.
- Hardening all round: CTnext no longer crashes on damaged settings, imports, plug-in
  messages or console data; quitting saves what was waiting and releases held keys.
- Export files carry your own pictures; backups are kept for a month.
- Plug-ins with network access reach the network only, not the Mac's local sockets (such
  as Docker's or the ssh agent's).

## 0.30 – 0.32

- Keep the Logi Plugin Service closed, from the menu of the menu bar icon.
- https for Home Assistant and Music Assistant.
- A key shows it when a plug-in cannot reach what it displays.

## 0.23 – 0.29

- The Inspector: a native macOS panel attached to the main window to edit a key, knob or
  the wheel: appearance, action, macros, wheel pages and the action with Fn held.
- Styles and accents per key, colours, and icons from symbols, apps or your own pictures.

## 0.19 – 0.22

- Plug-ins for Home Assistant and Music Assistant, with servers found on the network.
- Connections per plug-in, with access keys kept in the macOS keychain.
- Keys that span several positions, pictures from plug-ins (such as album art), and
  plug-in values on the wheel.
- The Plug-ins window is a native macOS window.

## 0.16 – 0.18

- Plug-ins: separate programs in a macOS sandbox that you allow one by one. The first
  one drives Bang & Olufsen speakers and televisions.
- Drag keys, pages and profiles to another place.

## 0.13 – 0.15

- CTnext's own icons (Tabler Icons) on keys and knobs.
- English next to Dutch, and more languages through a file of your own.
- A base profile and a Lightroom Classic profile of CTnext's own, ready-made profiles
  for other apps, and import of a profile from the original software (`.lp5`).

## 0.10 – 0.12

- Macros that run their steps in order and never type into another app than the one
  you started them in.
- Imported profiles ask before anything that runs a command or script is taken over.
- Hints on the console for what turning and pressing do; edit a control by pressing it.
- Actions to go to a profile and back.

## 0.5 – 0.9

- A Mac-style window with a real menu bar, copy and paste of keys and pages.
- Lamps of the round and square buttons, with their brightness.
- Keyboard mode and page keys 1–8; much faster switching between profiles.
- Clock, date, week number and moon as keys.

## 0.1 – 0.4

- The basics: keys, knobs, the wheel and its pages, profiles per app.
- The Lightroom Classic link: sliders, tools, masks, crop, filters and export presets.
- Undo and redo, backups, export and import of profiles, a log on disk.
- Reconnects after sleep, and takes the console over when the original software holds it.
