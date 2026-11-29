# CTnext

CTnext drives the **Loupedeck CT** console on macOS. The software the console came with
is no longer developed; CTnext is a replacement written from scratch, so the console
keeps working: keys with their own pictures, knobs, the wheel, pages and profiles per app.

![The CTnext window: profiles and pages on the left, the console with its keys, knobs and wheel in the middle, the Inspector on the right](release/pictures/main-window.png)

*CTnext in Dutch (it also speaks English): an album cover over four keys, a key that shows
an AI agent is done, the clock on the wheel, and the Inspector with a macro on a knob.*

CTnext is an independent hobby project. It is **not made, supported or endorsed by
Logitech or Loupedeck**, and it contains no code or artwork from their software. Names of
other products are used only to say what CTnext works with.

## What it does

- A profile per app: CTnext switches when another app comes to the front.
- Key pages, knob pages and wheel pages, with swipes to move between them.
- Actions: shortcuts, text, macros, opening apps, volume and media keys, shell commands.
- **Lightroom Classic**: sliders on the knobs and the wheel, tools, masks, crop, ratings
  and presets, through a small Lightroom plug-in that CTnext installs itself.
- Your old layout: a profile exported from the Loupedeck software (`.lp5`) can be
  imported (File → Import Original Loupedeck Profile…).
- Plug-ins that run in a sandbox. Four come with CTnext: Home Assistant, Music Assistant,
  Bang & Olufsen and AI agents. [app/plugins/README.md](app/plugins/README.md) says how
  to write one.
- English and Dutch.

## What you need

- A Loupedeck CT, connected by USB.
- A Mac with Apple silicon and macOS 13 or newer. CTnext is built and used on the current
  macOS only: older versions are untested, so tell us what you find.
- The original software must not hold the console at the same time. CTnext can keep the
  Logi Plugin Service closed for you (in the menu of its menu bar icon). Logi Options+
  is left alone.

## Installing

1. Download `CTnext-<version>.dmg` from
   [Releases](https://github.com/herwinjan/CTNext/releases) and open it.
2. Drag CTnext to the Applications folder and start it from there.

### The first start: a warning from macOS

CTnext is not checked ("notarized") by Apple, so macOS stops it the first time with
*"Apple could not verify CTnext is free of malware"*.

1. Click **Done**.
2. Open **System Settings → Privacy & Security** and scroll down.
3. Click **Open Anyway** next to CTnext, and confirm.

This is needed once per version you install. If you would rather not trust a download,
build CTnext yourself (below): a program you built yourself gets no warning.

### Permission

CTnext sends keystrokes to your apps. macOS asks you to allow that under **System
Settings → Privacy & Security → Accessibility**. After installing a new version you may
have to remove CTnext from that list and add it again; CTnext tells you when macOS does
not let it send keys.

## Setting up Lightroom Classic

CTnext talks to Lightroom Classic through a small plug-in of its own. You do not have to
download or copy anything: CTnext puts it in place.

1. **Start Lightroom Classic once** if you never did on this Mac, and quit it again.
   CTnext only installs its plug-in where Lightroom's own folder already exists.
2. **Add the Lightroom profile in CTnext.** Open CTnext's window, click **+** next to the
   profiles and choose **Lightroom Classic** under *Ready-made for*. CTnext now copies
   its plug-in to
   `~/Library/Application Support/Adobe/Lightroom/Modules/CTnext.lrplugin`.
3. **Start Lightroom Classic** (or quit and start it, if it was running). Lightroom
   loads the plug-in by itself.
4. **Check the link.** In CTnext's window, under the profile, it should say *Lightroom
   link active*. Turn a knob on the console with a photo open in Develop: the slider
   moves.

When it says *No connection with Lightroom Classic*:

- In Lightroom, choose **File → Plug-in Extras → Connect CTnext**.
- No CTnext in that menu? Choose **File → Plug-in Manager…**. If CTnext is listed but
  switched off, enable it. If it is not listed, click **Add** and pick `CTnext.lrplugin`;
  the button **Show plug-in in Lightroom** in CTnext opens the folder it is in.
- Still nothing? Click **Prepare the link again** in CTnext and restart Lightroom.

After an update of CTnext the plug-in renews itself; Lightroom does not have to restart.

Coming from the Loupedeck software? Export your Lightroom profile there (`.lp5`) and
choose **File → Import Original Loupedeck Profile…** in CTnext to take your pages along.
Commands CTnext cannot do yet show up in amber.

## Building it yourself

You need the Rust toolchain (`rustup`, or `brew install rust`) and Apple's command line
tools.

```sh
cd app
./bundle.sh          # builds, signs and installs CTnext.app, then starts it
./test.sh            # all checks; needs cargo-audit, and lua for the Lightroom tests
```

`./bundle.sh --dmg` makes the disk image of a release in `app/dist/`.

## Where things are

- Settings: `~/Library/Application Support/CTnext/instellingen.json`, with backups next
  to it.
- Log: `~/Library/Logs/CTnext/ctnext.log`.
- What changed per version: [CHANGELOG.md](CHANGELOG.md).
- Third-party parts and their licences: [ATTRIBUTION.md](ATTRIBUTION.md).

## Something not working?

Report it, or ask for what you miss, under
[Issues](https://github.com/herwinjan/CTNext/issues). Say which macOS you use and add the
last lines of the log when something goes wrong.

## Licence

MIT, see [LICENSE](LICENSE).
