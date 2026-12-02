# What is new in CTnext

A summary per version. Small fixes are grouped under the version they belong to.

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
