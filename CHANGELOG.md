# What is new in CTnext

A summary per version. Small fixes are grouped under the version they belong to.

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

- An Fn page: while you hold Fn, the console can show a page of the profile (your
  meters, say), with its keys and knobs working; let go, and you are back. Any other
  round or square button can do the same ("Show a page while held"). A double-click on
  the button in the window opens that page.
- A touch key can have up to 8 states, each with its own name, picture and action; each
  press does the state shown and goes to the next.
- Knobs can have their own actions while a console Fn button is held (Fn + turn left,
  right, press); while Fn is held, the knob's screen shows them.
- 0.48.1: the console after sleep (#8): while the console is dark CTnext sends it no
  pictures, and it lights up again only once macOS confirms a moment later that the
  screen is on and unlocked (some Macs say "screens awake" while they go to sleep, and
  lighting the console then kept the Mac from sleeping).
- 0.48.2: a new profile that is renamed before its app is chosen is still the one the
  window comes back to (#3); before, "Use the active app" could then set the app on the
  profile for all apps.
- 0.48.3, 0.48.4: after the Mac slept, however short (also when macOS only says
  afterwards that it woke), the console is connected afresh as soon as it lights up,
  instead of once it stops answering (#8).
- 0.48.5: the console is connected afresh as soon as macOS says the Mac woke, while it is
  still dark, so it is ready when it lights up.
- 0.48.6: Music Assistant: a cover that could not be fetched because the server did not
  answer (the network not up yet after waking) is tried again after 3 seconds instead of
  30.
- 0.48.7: a wheel screen that stayed black (#9) comes back by itself: a few seconds after
  the console comes on, CTnext sends all its screens once more, and the wheel's picture
  again every minute, also when nothing on it changed.

## 0.47 — December 2026

- New actions: a stopwatch on a touch key; switching the sound output (the key of the
  output in use is lit) and playing a sound file; opening a file or folder (a document,
  a folder, a virtual machine), picked with Choose…; "Open app" can only bring a running
  app to the front, without a new window.
- Meters of the Mac on a touch key or beside a knob: processor and graphics (GPU) load,
  memory with its pressure, the battery (charging or not, plugged in or not).
- A plug-in for OBS Studio: record, stream, scenes, mute an audio source, virtual
  camera, replay buffer; the keys show what is going on.
- The console after sleep (#8): the log says when the Mac slept, woke, was locked or
  unlocked; while the console is dark CTnext checks every few seconds whether macOS still
  has a reason for it, and lights it again when not (it never keeps the Mac awake).
- A plug-in the profiles use that cannot work now is shown at the top of the window.
- A Control-click opens the menus as a right-click does; actions that only show on a
  touch key's screen are greyed out elsewhere; after quitting the app of the profile
  shown, the console goes back to the profile for all apps.
- The steps are in the lines 0.46.9 to 0.46.20 below.
- 0.47.1: the console comes on as soon as the screens wake or the Mac is unlocked (some
  Macs say "woke" much later, #8); a sound output without a volume of its own is said in
  plain words.
- 0.47.2: Premiere Pro commands of an imported profile press your own Premiere
  shortcuts, read from Premiere's shortcut file (.kys); File → "Use a Premiere Pro
  Shortcut File…" does it again with a file you choose (#2).
- 0.47.3: the letters on a key's tile take a slash, dash, & or + as a break between
  words ("Schwarz/Weiß" → SW), and a key can have letters of its own (Appearance →
  Letters) (#7).
- 0.46.9: a Control-click opens the menus in CTnext's window, as a right-click does.
- 0.46.10: a new action, "Open file or folder": opens it as a double-click in Finder
  does (a document, a folder, a virtual machine in VMware Fusion); Choose… picks it.
- 0.46.11: when the app of the profile shown is quit and CTnext's own window comes to
  the front, the console goes back to the profile for all apps (it stayed).
- 0.46.12: a new action, "Stopwatch": a touch key with a running time; tap to start or
  pause, hold to set it back to zero.
- 0.46.13: a touch key can show the Mac's processor load, memory in use or battery, with
  a bar (in "Info on the key").
- 0.46.14: new actions "Sound output" (switch to an output, or the next one) and "Play a
  sound" (a sound file; pressed again, it stops).
- 0.46.15: a plug-in that the profiles use but that cannot work now (stopped, changed,
  switched off) is shown at the top of the window, with the way to the plug-ins.
- 0.46.16: a new plug-in for OBS Studio (through its built-in WebSocket server): record,
  stream, scenes, mute an audio source, virtual camera, save the replay buffer; the keys
  show what is going on.
- 0.46.17: Try starts or pauses a stopwatch key; actions that only show on a touch key's
  screen are greyed out for knobs, buttons, the wheel and macro steps.
- 0.46.19: meters say more (battery charging or not and plugged in or not, memory
  pressure), a graphics (GPU) meter, processor and GPU on one key, and the clock and
  meters can show beside a knob.
- 0.46.20: a sound output key is lit while its output is in use (the others dimmed).

## 0.46 — December 2026

A bug-fix version: nothing new to learn, CTnext is sturdier. Found in an outside review
of the code; most of it you would never see.

- Renaming a page while the list changes (a page removed, another profile chosen) could
  stop CTnext or give the name to the wrong page; it now renames only what you were
  renaming.
- What an AI agent changed while CTnext's window was closed can be undone with ⌘Z too.
- After you refuse an AI agent's request to set up something that starts a program,
  CTnext does not ask again for that agent for half a minute.
- A Raycast link that already has a "?" works with arguments.
- Plug-ins: a message of exactly the largest allowed size is taken, long lists from
  Bang & Olufsen and Music Assistant stay within it, a plug-in that cannot start says so
  and is tried again, and its messages no longer pile up in the window without end.
- Macros inside macros from a settings file are kept shallow, and very large ones stop at
  the limit instead of being written out first.
- Files CTnext reads (Raycast extensions, Lightroom's export presets, an imported
  original profile) are read with a size limit; a damaged or cut-off one is skipped.
- Smaller fixes in the plug-ins window, the icon for DaVinci Resolve in the list of
  apps, and a rare mix-up right after importing an original profile.
- 0.46.1: Try on a shortcut (or typed text) presses it in the app that was in front
  before CTnext, not in CTnext's own window; a profile can be renamed from its
  right-click menu; the JSON reader is updated after a security advisory.
- 0.46.2: Finder is in the list of apps (to open it, or to make a profile for it).
- 0.46.3: when Try cannot bring the app to the front, the log says that nothing was
  pressed (before, nothing seemed to happen).
- 0.46.4: a profile's right-click menu can also duplicate, export and delete it, and
  make a new empty profile.
- 0.46.5: right-click menus for pages (new page after it, delete), workspace headings
  (rename, new page in it) and the knob page chooser (rename, duplicate, new, delete).
- 0.46.6: the edit panel no longer grows and shrinks when switching between Action,
  Appearance and More (it is a little wider, and every tab fits it in each language).
- 0.46.7: "Empty profile" makes a profile with one empty page (it was a copy of the
  general profile, #6); the round and square buttons keep their standard work.
- 0.46.8: "Open app" can only bring a running app to the front, without the new window
  opening it gives when it has none (Finder).

## 0.45 — December 2026

- Final Cut Pro 13: the colour board, curves and wheels, and an effect or transition on a
  key work again; "Volume" is a Final Cut Pro control, with the commands of Modify →
  Adjust Volume for a button; Try brings Final Cut Pro or DaVinci Resolve to the front.
- Lightroom Classic: the Library's Quick Develop dials step there without going to
  Develop, and the Defringe dials move 1 per click.
- New actions: a mouse click, a clipboard key that shows and pastes what you copied, the
  Mac screen's brightness, and showing CTnext's window; a touch key can have two states.
- Imported profiles: knob pages can be added and edited, workspaces are shown and can be
  changed, more original commands come over (mouse clicks, the default profile), and a
  profile imported earlier picks up what CTnext knows now.
- Each profile comes back on the page you left it on; the console goes dark while the Mac
  is locked or asleep; a knob can have a small text of its own.
- A macro that types key by key or clicks is asked about first, as one that types text.
- The steps are in the lines 0.44.1 to 0.44.34 below.
- 0.45.2: in the drawing of the console, knobs and the round and square buttons can be
  dragged onto another one again, as the touch keys can (only those could).
- 0.45.3: a profile made in CTnext can give its knobs pages of their own, switched apart
  from the keys (as in an imported profile), and put them back with the key pages.
- 0.45.4: the grey text in a knob's "Small text" field says it is automatic, and "Use"
  puts it in the field for real, to change it from there.
- 0.45.5: Lightroom Classic's develop presets can be chosen for a key, in the list of
  Lightroom commands (Lightroom tells CTnext which presets it has).
- 0.45.6: export presets that come with Lightroom or another plug-in show their name as
  Lightroom shows it, not as "$$$/…".
- 0.45.7: an imported Premiere Pro profile comes forward with today's Premiere Pro (the
  original file names it "Adobe Premiere Pro CC"), also one imported before.
- 0.44.1: in a profile with its own knob pages (an imported one) you can add, copy,
  rename and delete knob pages, under KNOBS in the window's sidebar.
- 0.44.2: a knob can have a small text of your own under its name, in place of what
  CTnext says it does ("● Shift+Z").
- 0.44.3: the page list shows the workspaces of a profile that has them (an imported
  one); double-click a workspace's name to rename it; right-click a page → Workspace to
  move it to another, none or a new one.
- 0.44.4: when no profile is for all apps, the window says so (the console then keeps the
  last profile in an app without its own), with a button to make the main profile the
  one for all apps.
- 0.44.5: a new action "Clipboard: show and paste": a touch key shows the start of what
  you copied and pastes it when pressed; what an app marks as secret (a password) is not
  shown.
- 0.44.6: a touch key can have two states (on/off), each with its own name, picture and
  action; a press does what the state shown does and switches to the other.
- 0.44.7: two new macOS functions, "Mac screen brighter" and "Mac screen darker" (the
  Mac's brightness keys), for a knob.
- 0.44.8: the second state of a key with two has its own colour, style and accent too.
- 0.44.9: a new action "Mouse click" (left, right or double, with Alt, Cmd, Shift or Ctrl
  held), and the macOS function "Show the CTnext window"; an original profile takes its
  mouse clicks, its settings key and its clipboard folder over with them. An original
  profile under another file name is recognised when importing. AI agents know the new
  actions and can set a knob's small text and a key's second state.
- 0.44.10: the console goes dark (screens and lamps) while the Mac is locked, its screens
  sleep or the Mac sleeps, and lights up again after.
- 0.44.11: the brightness dial of the original default profile becomes the Mac screen's
  brightness when imported, not the console's.
- 0.44.12: pressing the volume dial of the original default profile mutes; profiles
  imported earlier take over the commands CTnext knows now (only on keys still amber).
- 0.44.13: CTnext's shortcut set for Final Cut Pro gives a key first to the commands the
  original profiles use ("Reset Volume (0db)" had none); after making a new set, the
  Final Cut profiles follow keys that moved and amber keys get theirs, without importing
  again.
- 0.44.15: "Volume" is a Final Cut Pro control (turn 1 dB, press back to 0 dB, through
  Final Cut's own commands); an imported volume dial without a press gets the reset.
- 0.44.16: the commands of Final Cut's Modify → Adjust Volume (up, down, reset to 0 dB,
  silence, absolute, relative) can be chosen for a button.
- 0.44.17: Try on a Final Cut Pro or DaVinci Resolve action brings that app to the front
  first, then does it (greyed out while the app does not run).
- 0.44.18: more buttons and menu items are greyed out with a reason instead of hidden;
  the rename button of a knob page shows a word (its sign was missing from the font).
- 0.44.19: AI agents can add and rename knob pages, put pages in workspaces and rename
  workspaces; the overview shows each page's workspace.
- 0.44.20: sixteen symbols of our own for Final Cut Pro and Capture One commands (trim,
  blade, keyframe, waveform, levels, mask…); imported Capture One commands get symbols.
- 0.44.21: Final Cut Pro 13: the colour corrections are found again, and the right kind is
  chosen (Final Cut 13 has one more, "Match Color").
- 0.44.22: Final Cut Pro 13: the colour corrections are also found on a clip that has some.
- 0.44.23: Final Cut Pro 13: an effect or transition on a key is applied again (its search
  field is typed into), and ⌘Z afterwards undoes the effect.
- 0.44.24: a Lightroom Classic profile imported earlier takes the commands CTnext knows now
  (Quick Develop clarity and contrast), on keys and dials still amber.
- 0.44.25: a Final Cut profile imported earlier gets the new symbols where it still has
  the old stand-in (a symbol you chose stays).
- 0.44.28: Lightroom Classic's Quick Develop dials (Library) step there without going to
  Develop, as in the original.
- 0.44.30: Lightroom Classic's Defringe dials move 1 per click (Lightroom's own step is 5
  of 0–20, so they crossed the whole range).
- 0.44.31: each profile remembers the key, knob and wheel page it was on: coming back to
  its app shows them again (while CTnext runs).
- 0.44.32: a plug-in's actions that show something live are listed after the ones that do
  something, marked "shows live", with a line on what the key shows.
- 0.44.33: a macro inside a macro can be unfolded into it in the Inspector, so each of its
  steps can be changed there.
- 0.44.34: fixes from a review before the release (clearing a key's second state, live
  values in a second state, dial turns when amber keys are updated, Final Cut without
  CTnext's own set); a macro that types key by key or clicks is asked about first, as
  one that types text.

## 0.44 — December 2026

- CTnext tells you when a newer version is out (once a day it asks GitHub for the newest
  version number; it sends nothing about you and installs nothing; switch it off in
  Settings → General).
- Lightroom Classic: the round buttons of an imported profile switch Lightroom to the
  Library or Develop as in the original; the brush and gradient keys work in Lightroom 11
  and later; the dot on the wheel's ring shows where the chosen slider stands, with marks
  for its ends and its zero.
- The wheel's screen: slide a finger through a list of sliders like a scroll wheel, swipe
  sideways back to the wheel page you came from, and quick taps count.
- Scrolling is smooth, as with a trackpad.
- Safety fixes from outside reviews (what an AI agent or an imported profile may
  start, very large or looping files, a key that could stay held).
- The steps are in the lines 0.43.1 to 0.43.18 below.
- 0.43.1: CTnext tells you when a newer version is out (it asks GitHub once a day for the
  newest version number, sends nothing about you and installs nothing; switch it off in
  Settings → General).
- 0.43.2: safety: a question about actions that start something only offers to take them
  when it shows all of them (an AI agent's request that does not fit is refused); an
  imported original Loupedeck profile is checked like any profile from outside (its
  macros can type text); a settings file is read up to 100 MB; a slow program can no
  longer hold the door for AI agents. *Try* is greyed out for a Final Cut Pro or DaVinci
  Resolve action.
- 0.43.3: an original Lightroom profile with a macro that calls itself no longer makes
  CTnext hang; a held Cmd, Shift, Alt, Ctrl or Fn no longer stays down when the console
  reports a press twice; a profile can no longer grow past 100 pages (it could not be
  imported again); DaVinci Resolve's controls are looked up again at each new turn.
- 0.43.4: a held key is also let go when the profile changed while its button was down;
  a very large macro in an original Lightroom profile costs no more work than a small one.
- 0.43.5: the brush, linear gradient and radial gradient keys work again in Lightroom
  Classic 11 and later (they are masks there); scrolling is smooth, as with a trackpad.
- 0.43.6: in an imported Lightroom Classic profile, a round button that goes to a
  workspace also switches Lightroom to that workspace's module (Library or Develop), as
  in the original.
- 0.43.7: after removing profiles the wheel and knobs show pages of the profile you see;
  a plug-in with a problem shows "(!)" on the wheel and knob screens (the warning sign
  was an empty box).
- 0.43.8: "Library (grid)" and "Library (loupe)" switch Lightroom Classic to the Library
  first (from Develop they did nothing).
- 0.43.9: on a list page of the wheel, slide a finger up or down to go through its
  sliders, a notch at a time with a tick, like a scroll wheel.
- 0.43.10: a wheel page opened from another one (a selector's area) goes back to it
  with a swipe sideways over the wheel's screen.
- 0.43.12: quick taps on the wheel's screen count again (only short still touches on
  its outer rim, which the console makes up itself, are ignored).
- 0.43.13: in Lightroom Classic the dot on the wheel's ring shows where the chosen slider
  stands (also after a change with the mouse), not how far the wheel was turned.
- 0.43.14: marks beside the ring for that slider's two ends and its zero.
- 0.43.15: a double-click on a button that switches Lightroom's module and goes to a
  page goes to that page again; a key with an action but no name or picture shows what
  it does in grey.

## 0.43 — December 2026

- The pictures you put on keys in the original Loupedeck software come over with an
  imported profile, and fill the key.
- A key without a picture shows its name only. The tile with two letters is off unless
  you switch it on in Settings; your own choice is kept if you used CTnext before.
- The arrows around the console in the window go through all pages of a profile (in an
  imported profile they did nothing on its Home page), and are grey at the end of the list.
- A page of an imported profile no longer gets the colour that looks like "not
  available"; a name with a slash breaks there; a long name on a side screen no longer
  runs through the line under it.
- The steps are in the lines 0.42.6 to 0.42.11 below.

## 0.42 — December 2026

- Final Cut Pro, far beyond shortcuts: the colour wheels, the colour board, the curves
  and the Color Adjustments on a dial, a colour wheel on the wheel's screen, a clip's
  opacity, scale, rotation and position, an effect or a transition on a key, and a
  shortcut set in which the commands without a key have one. Tried with Final Cut Pro
  11.2; tell us how it goes with yours.
- An imported original profile is laid out as the original software showed it: it starts
  on its Home page, the pages follow the workspaces and swiping stays inside one.
- Shortcuts are pressed as the keyboard in use has them (German, French…), and Final Cut
  Pro's keys are read in the language it runs in.
- An original Capture One profile works with the shortcut set the original software made
  (not yet tried with Capture One: we do not have it).
- The steps are in the lines 0.41.3 to 0.41.27 below; three of them were test versions.
- 0.42.1: applying an effect or a transition in Final Cut Pro 13 (its browser is built
  differently, and a large library made looking for it take seconds); a profile you just
  made stays the one shown when you come back from the app you want to give it; the
  commands of an original Premiere Pro profile get names you can read.
- 0.42.2: an original profile for an app the original software had no plug-in for (DaVinci
  Resolve) is for that app, not for all apps; the plus and minus of the number pad and a
  few more key names are taken over.
- 0.42.3: an imported DaVinci Resolve profile gets a wheel page *Jog / Shuttle / Scroll*:
  tap an area on the wheel's screen to choose how the wheel turns (a frame at a time,
  playing faster with every click, or a second at a time).
- 0.42.4: the areas on the wheel's screen show a symbol; keys, dials and wheel areas of
  an imported profile get one of CTnext's symbols by their name (play, stop, zoom…).
- 0.42.5: DaVinci Resolve's colour controls on a dial or the wheel (temperature, tint,
  contrast, saturation, hue, lift, gamma, gain, offset…): choose *DaVinci Resolve
  control*. The colour pages of an imported Resolve profile get dials and a wheel for
  them, in place of dials that drag the mouse.
- 0.42.6: a page of an imported profile no longer gets the colour that looks like "not
  available"; a name with a slash breaks there ("Play/" "Pause").
- 0.42.7: the pictures you put on keys in the original software come over with an
  imported profile; an empty area on the wheel's screen is no longer drawn.
- 0.42.8: the arrows around the console in the window go through all pages of an imported
  profile (they did nothing on its Home page); an arrow at the end of the list is grey.
- 0.42.9: a key without a picture shows its name only; the tile with two letters is off
  unless you switch it on in Settings (your own choice is kept if you used CTnext before).
- 0.42.10: the name on a key without a picture is a little smaller.
- 0.42.11: a long name on a side screen no longer runs through its symbol and the line
  under it.

## 0.41 — November 2026

- An AI agent can set up your console: CTnext has an MCP server built in. It is off until
  you turn it on in Settings; actions that start something are shown to you first, and
  every change can be undone.
- The Loupedeck Live and the Razer Stream Controller, as a test version: built from public
  descriptions, not yet tried on a real one.
- 0.41.2: original Loupedeck profiles of other apps than Lightroom Classic can be
  imported (pages, your own shortcuts and macros; for Final Cut Pro also most of its
  commands); readable text and symbols on a Mac in the light look; an app that runs
  inside the app you chose for a profile now switches to that profile.
- 0.41.3: importing a Final Cut Pro profile also makes the editing dials work (zoom, clip
  height, volume, frame by frame, nudge, next edit or marker). The colour dials do not.
- 0.41.4: the Home button of an imported original profile goes to the page the original
  called home, not always to the first page.
- 0.41.5: Final Cut Pro's colour controls on a dial (temperature, tint, hue, mix, and per
  colour wheel saturation, brightness, red, green and blue); the colour dials of an
  imported Final Cut Pro profile work. Tried with Final Cut Pro 11 only.
- 0.41.6: Final Cut Pro's colour board on a dial too (colour, angle, saturation and
  exposure per puck).
- 0.41.7: a Final Cut Pro colour dial opens the Color inspector and chooses the clip's
  colour wheels or colour board itself; a key can add a colour correction to the clip.
- 0.41.9: *File → Shortcut Set for Final Cut Pro…* makes a shortcut set for Final Cut Pro
  in which the commands without a key have one, so keys of the console can do them.
- 0.41.10: a clip's opacity, scale, rotation and position in Final Cut Pro on a dial.
- 0.41.11: an effect or a transition of Final Cut Pro on a key, by its name.
- 0.41.13: importing a Final Cut Pro profile also makes its jog and shuttle wheel pages
  and its "Select Edit" dial work.
- 0.41.14: Final Cut Pro's Color Adjustments (contrast, exposure…) on a dial; a colour
  wheel on the wheel's screen that follows your finger (not yet tried on a console);
  importing reads a profile's own dials.
- 0.41.18: shortcuts are pressed as the keyboard in use has them (on a German keyboard Z
  and Y, plus and minus went to the wrong keys); Final Cut Pro's standard keys are read
  in the language Final Cut runs in; the shortcut set for Final Cut Pro no longer gives
  out a key you gave to a workspace or a menu item yourself (make the set again).
- 0.41.19: making the shortcut set for Final Cut Pro again no longer stops with "Final
  Cut Pro uses the set CTnext made before" while your own set is in use there.
- 0.41.20: *Use the active app* no longer chooses CTnext itself; an original profile's
  shortcuts with keys named by their place (Oem2, Oem6…) are taken over; applying a Final
  Cut Pro effect stops looking after a few seconds instead of blocking later presses; a
  command that is only a code is no longer shown as a row of letters and digits; an
  original Capture One profile works with the shortcut set the original software made
  (dials, ratings, colour tags, tools; not yet tried with Capture One).
- 0.41.21: in an imported Final Cut Pro profile the keys that go to a colour page now
  make Final Cut Pro show that correction too (import the profile again); turns of a
  colour dial made while Final Cut Pro switches correction are no longer lost; an
  original profile can be chosen in *Import Profile…* as well.
- 0.41.22: Final Cut Pro profiles imported earlier get that step once at the start; no
  need to import again for it.
- 0.41.23: an imported original profile looks like it did in the original software: it
  starts on its Home page, its pages are in the order of the workspaces and swiping
  stays inside a workspace; keys and dials of a Final Cut Pro profile get one of
  CTnext's own symbols where one fits. Import the profile again for this.
- 0.41.24: the *Color Board* key of an imported Final Cut Pro profile gets dials for the
  colour board itself (colour, saturation and exposure of the four pucks) instead of
  dials that drag the mouse; the keys that switch the board's tab switch the dials along.
- 0.41.25: Final Cut Pro's curves on a dial: the dark and the light end of the four colour
  curves, and the ends of three of the hue/saturation curves. The *Curves / HueSat* page
  of an imported profile gets these dials and keys for them.
- 0.41.26: an imported Final Cut Pro profile, gone through from start to end: dials that
  pressed keys of the original software's own shortcut set (volume, select edit…) press
  Final Cut Pro's own keys; the keys for one colour wheel put that wheel on the wheel's
  screen; a swipe over the wheel's screen goes to the next wheel page of the workspace;
  the *Select Clip* dial works.
- 0.41.27: a dial of an original profile that scrolls (Capture One's *Zoom In/Out*) scrolls.

## 0.40 — November 2026

- First public version: readme, MIT licence, a disk image to install from.
- The menu item in Lightroom follows Lightroom's language (English or Dutch).
- A new Lightroom profile puts its link in Lightroom at once.
- 0.40.1: choosing another language asks to restart CTnext at once.
- 0.40.2: German, next to English and Dutch.
- 0.40.3: a separate download for Intel Macs, as a test version (not yet tried on a real Intel Mac).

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
- Plug-ins with network access reach the network only, not local services on the Mac.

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
