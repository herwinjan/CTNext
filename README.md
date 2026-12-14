# CTnext

CTnext drives the **Loupedeck CT** console on macOS. The software the console came with
is no longer developed; CTnext is a replacement written from scratch, so the console
keeps working: keys with their own pictures, knobs, the wheel, pages and profiles per app.

![The CTnext window: profiles and pages on the left, the console with its keys, knobs and wheel in the middle, the Inspector on the right](release/pictures/main-window.png)

*A profile per app on the left, an album cover over four keys, the clock on the wheel, and
the Inspector with what a key does. Key names are your own (here in Dutch).*

CTnext is an independent hobby project. It is **not made, supported or endorsed by
Logitech or Loupedeck**, and it contains no code or artwork from their software. Names of
other products are used only to say what CTnext works with.

## What it does

**The console**
- A profile per app: CTnext switches when another app comes to the front. For an app
  without a ready-made profile: click **+** under the profiles, then choose the app under
  **Profile settings → For app**.
- Key pages, knob pages and wheel pages, with swipes between them; a page that shows
  while you hold **Fn** (your meters or graphs, say), with Fn working for the console,
  the Mac or both; the wheel's screen as areas to tap, a list to scroll through, a clock
  or a colour wheel, and a tap with two fingers to go back to the page's own wheel.
- Keys over several positions (an album cover over four keys), keys with up to 8 states
  (on/off, or a round of choices), styles, colours, symbols, apps' icons or your own
  pictures; the lamps of the round and square buttons.
- The console goes dark while the Mac is locked or asleep, and is back as soon as you are.

**Apps**
- **Lightroom Classic**: sliders on the knobs and the wheel, tools, masks, crop, ratings,
  develop and export presets, through a small Lightroom plug-in that CTnext installs
  itself. See [Setting up Lightroom Classic](#setting-up-lightroom-classic).
- **Final Cut Pro**: colour wheels, colour board, curves and colour adjustments on the
  knobs and the wheel, a clip's opacity, scale and position, effects and transitions on a
  key, and a shortcut set in which the commands without a key have one.
- **DaVinci Resolve**: its colour controls on the knobs and the wheel; jog and shuttle.
- **Premiere Pro**: your original profile's commands press your own shortcuts, and its
  dials turn a clip's position, scale, opacity, crop and Lumetri Color through CTnext's
  panel in Premiere (a test version).
- **Capture One**: your original profile's commands press your own shortcuts.
- Your old layout: a profile exported from the Loupedeck software (`.lp5`) can be
  imported. See [Bringing your old profiles along](#bringing-your-old-profiles-along).
- Shortcuts are pressed as your keyboard has them (German, French…).

**Actions**
- Shortcuts, text, macros, opening apps, files and folders, links, shell commands,
  Raycast, mouse clicks, volume, media keys, the sound output, playing a sound, the Mac
  screen's brightness, and going to a page or profile.
- **Pause and resume**: one press pauses what plays (on the Mac, and on your Bang &
  Olufsen or Music Assistant player), the next plays exactly that again.

**What a key can show**
- The clock, date, week and moon; a stopwatch; what you copied (and paste it).
- The Mac's processor, graphics, memory (with its pressure) and battery.
- A plug-in's value (a temperature, solar power, what is playing) large, with a **graph**
  of the last 15 minutes, hour or day, and **red** above or below a limit you set. Graphs
  keep measuring on every page, so a page of graphs is full when you open it.

**Plug-ins**
- Separate programs in a macOS sandbox, each allowed by you. Five come with CTnext:
  **Home Assistant**, **Music Assistant**, **Bang & Olufsen**, **OBS Studio** and **AI
  agents** (which coding agent is busy or waiting). [app/plugins/README.md](app/plugins/README.md)
  says how to write one.

**AI agents (MCP)**
- CTnext has an **MCP server** built in: an AI agent such as Claude Code or Codex can read
  your profiles and pages and set up keys, knobs, buttons and the wheel for you (*"make a
  page for Photoshop with my ten most used tools"*). Off until you switch it on; actions
  that start something are shown to you first, and every change can be undone. See
  [Letting an AI agent set up your console](#letting-an-ai-agent-set-up-your-console).

**And**
- Undo and redo of every change, backups, export and import of profiles.
- CTnext tells you when a newer version is out.
- English, Dutch and German; more languages can be added as a file
  ([app/locales/README.md](app/locales/README.md)).

## What you need

- A Loupedeck CT, connected by USB.
- **A Loupedeck Live or Razer Stream Controller: a test version.** CTnext treats it as a
  CT without the wheel and the square buttons, and draws it that way. This was built
  from public descriptions of the device: nobody has tried it on a real one yet. If you
  have one, please connect it and
  [tell us what happens](https://github.com/herwinjan/CTNext/issues): do the keys show,
  do the knobs and the eight round buttons work, do the lamps light? If CTnext does not
  see which console it is, choose it under **Settings → Device → Console**. The Live S
  and the Loupedeck+ are other devices and do not work.
- A Mac with Apple silicon and macOS 13 or newer. CTnext is built and used on the current
  macOS only: older versions are untested, so tell us what you find.
- **A Mac with an Intel processor** has a download of its own. We build it on a Mac with
  Apple silicon; a user reported that it works on an Intel Mac.
- The original software must not hold the console at the same time. CTnext can keep the
  Logi Plugin Service closed for you (in the menu of its menu bar icon). Logi Options+
  is left alone.

## Installing

1. Download the disk image from
   [Releases](https://github.com/herwinjan/CTNext/releases) and open it:
   `CTnext-<version>.dmg` for a Mac with Apple silicon, `CTnext-<version>-intel.dmg`
   for a Mac with an Intel processor. Not sure which you have? Choose **About This
   Mac** in the Apple menu: it says *Chip: Apple M…* or *Processor: … Intel …*.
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

### New versions

Once a day CTnext asks GitHub for the number of the newest version, and tells you in its
window and in its menu when there is a newer one, with the way to this page. Nothing
about you or your settings is sent, and nothing is installed for you. Switch it off in
**Settings → General** if you would rather look yourself.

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

## Bringing your old profiles along

In the Loupedeck software, export the profile (`.lp5`). In CTnext choose **File → Import
Original Loupedeck Profile…** and pick that file. CTnext makes a new profile from it and
tells you what it took over.

- **Lightroom Classic**: the fullest import, see above.
- **Any other app** (Final Cut Pro, Premiere Pro, Photoshop, your own profiles…): the
  pages, their names and how they link to each other, the knob and wheel pages, your own
  shortcuts and macros all come over and work.
- The profile is laid out as the original showed it: it starts on its Home page, the
  pages are in the order of the original's workspaces, and swiping stays inside a
  workspace (a key or a round button takes you to another one). A swipe sideways over
  the wheel's screen goes to the next wheel page of the workspace.
- The commands of the app's Loupedeck plug-in ("Trim start") are another matter: the file
  only holds their *name*, not what they did. They land on the right key under that name,
  in amber. Select such a key and give it a shortcut of your own.
- **Final Cut Pro** does better: most of its commands are Final Cut's own, and CTnext
  looks up their keys in the Final Cut Pro on your Mac. The editing dials work too (zoom,
  clip height, volume, frame by frame, nudge, next edit or marker), and the wheel pages
  for moving through the film: the jog wheel steps a frame at a time (press: play or
  pause), the shuttle plays backward or forward, faster with every click (press: stop).
  - **The colour dials** work as well: temperature, tint, mix, and for each of the four
    colour wheels its saturation, brightness and red, green and blue. Final Cut Pro has no
    key for these, so CTnext sets them in Final Cut's Color inspector itself, while
    Final Cut Pro is in front. Turn a dial and CTnext opens the Color inspector and
    chooses the clip's colour wheels; a clip that has none gets them. The four wheels
    must show together (view *All Wheels*). Pressing the dial puts the control back.
  - You can put these on a dial yourself too: choose *Final Cut Pro control* as the action.
    That list also has the **colour board**: per puck (global, shadows, midtones,
    highlights) the colour amount and angle, the saturation and the exposure. CTnext
    chooses the right tab of the board itself. And for a key: adding colour wheels, a
    colour board, colour curves, hue/saturation curves or colour adjustments to the clip.
  - It also has the controls of the **Color Adjustments** correction (exposure, contrast,
    brightness, highlights, black point, shadows, saturation, and the warmth and tint of
    highlights, midtones and shadows).
  - **A colour wheel on the wheel's screen**: a wheel page with the layout *Colour wheel
    (Final Cut Pro)* shows a ring of colours. Slide a finger over it and that colour wheel
    of Final Cut Pro is pushed the same way; turn the wheel for its saturation and press
    it to take the colour out again. The colour wheel pages of an original profile become
    these. This part is new and has not been tried on a console yet.
  - The same action turns a clip's **opacity, scale, rotation and position** (with the
    Video inspector showing, *Compositing* and *Transform* unfolded).
  - **An effect or a transition on a key**: choose *Final Cut Pro effect or transition* and
    type its name as Final Cut's browser shows it (in Final Cut's language). CTnext looks
    it up in the browser and double-clicks it, so the pointer jumps there and back for a
    moment. A name that fits more than one effect is not guessed: nothing is applied.
  - **Commands without a key.** Some commands of Final Cut Pro have no key in its standard
    set (switching a clip's effects off, audio fades, a new library…), so they stay amber.
    Choose *File → Shortcut Set for Final Cut Pro…* and CTnext makes a shortcut set in
    which they have one: your own keys stay as they are, the commands without a key get a
    free combination with Control. You import that file in Final Cut Pro yourself
    (*Final Cut Pro → Command Sets → Import…*) and choose it there (*Command Sets →
    CTnext*); nothing changes in Final Cut Pro until you do. Then import your original
    profile again. If you use a set of your own in Final Cut Pro, export it first
    (*Command Sets → Export…*) and let CTnext start from that one.
  - **The colour board and the curves.** The *Color Board* key of an original profile
    leads to dials for the board itself (colour, saturation and exposure of its four
    pucks), and the *Curves / HueSat* page gets dials for the dark and the light end of
    the four colour curves and for the ends of three of the hue/saturation curves. A key
    that goes to a colour page makes Final Cut Pro show that correction.
  - Keys and dials get one of CTnext's own symbols where one fits. The original's
    pictures are not taken over.
  - This is new and tried with Final Cut Pro 11 only; tell us how it goes with yours.
- **DaVinci Resolve**: an original Resolve profile is shortcuts only, and they come over.
  On top of that CTnext turns the colour controls of Resolve's Color page itself (choose
  *DaVinci Resolve control* as the action): temperature, tint, contrast, pivot,
  saturation, hue, and of lift, gamma, gain and offset the brightness and red, green and
  blue. Resolve has no keys for these; CTnext drags over the control's number as you
  would with the mouse, so the pointer goes there while you turn and comes back
  afterwards. Resolve must be in front and show its colour wheels (*Primaries*). The
  colour pages of an imported profile get dials and a wheel page for these, and every
  workspace gets a wheel page *Jog / Shuttle / Scroll*. Tried with DaVinci Resolve 21 in
  English.
- **Premiere Pro**: the original's Premiere commands come over by name and press the
  shortcuts of your own Premiere Pro: CTnext reads Premiere's shortcut file (`.kys`).
  With another set in Premiere, choose **File → Use a Premiere Pro Shortcut File…**.
  The original's dials that change a setting of a clip (Motion, Opacity, Crop and Lumetri
  Color) go through CTnext's own panel in Premiere: choose **File → Connect Premiere
  Pro…**, click *Install* in Creative Cloud, then in Premiere **Window → UXP Plugins →
  CTnext** and dock the panel. While it is open, those dials change the clips you select
  (Lumetri Color must be on the clip; settings with keyframes are left alone for now).
  Needs Premiere Pro 25.6 or newer. **A test version:** it was made without a Premiere to
  try it on; the panel's *Report for CTnext* button writes what Premiere shows of the
  selected clip into CTnext's log, which helps put it right.
- **Capture One**: the original software worked with keys here too. It put a shortcut set
  of its own in Capture One (*LogiPlugin_Default*), in which Capture One's commands have
  a key, also "exposure up" and "exposure down". If that set is still on your Mac, CTnext
  reads it when you import your original Capture One profile: the dials (exposure,
  contrast, white balance, colour balance…), ratings, colour tags, cursor tools and layer
  commands then press those keys. They work as long as that set is the one chosen in
  Capture One (*Capture One → Edit Keyboard Shortcuts…*). What stays amber: pressing a
  dial to reset one slider and commands that toggle, for which that set has no key.
  **Not tried with Capture One yet**: we do not have it. Tell us how it goes.
- Pictures you put on keys yourself in the original software are in the file and come
  over onto those keys. The original's own pictures are not in the file: there CTnext
  shows its own symbol where it has one that fits, or you choose one in the Inspector.
- Shortcuts are pressed as the keyboard in use has them, so a profile works on a German or
  French keyboard too.

This part is new. If a profile comes in wrong, please
[report it](https://github.com/herwinjan/CTNext/issues) and attach the `.lp5` file.

## Letting an AI agent set up your console

CTnext has an MCP server built in, so an AI agent (Claude, Codex and others that speak the
Model Context Protocol) can lay out your console for you: *"make a page for Photoshop
with my ten most used tools"*.

1. In CTnext, open **Settings → General** and turn on **Let AI agents on this Mac set up
   the console**. It is off until you do.
2. Give your agent CTnext as an MCP server. The command is shown under that switch. For
   Claude Code:

   ```sh
   claude mcp add ctnext -- /Applications/CTnext.app/Contents/MacOS/ctnext --mcp
   ```

   For an agent with a settings file:

   ```json
   { "mcpServers": { "ctnext": { "command": "/Applications/CTnext.app/Contents/MacOS/ctnext", "args": ["--mcp"] } } }
   ```

3. Start a new conversation with your agent (in Claude Code, `/mcp` should now list
   **ctnext** as connected) and ask for what you want. CTnext must be running.

Three things to try, with CTnext's window open so you see them happen:

- *"Which profiles and pages does my CTnext have?"* Your agent only reads.
- *"Add a page 'Test' to the General profile, with Copy on key 1 and Paste on key 2,
  each with a fitting icon."* The page appears; ⌘Z in CTnext takes it away again.
- *"Put a key on that page that opens Safari."* CTnext asks you first.

Not working?

- *"CTnext is not running, or agents are switched off"*: the switch of step 1 is off, or
  CTnext was quit.
- **ctnext** is not listed by your agent: the conversation was started before step 2,
  or (Claude Code) you added it in another folder; add `--scope user` after `add` to
  have it everywhere.

To stop: turn the switch off in CTnext (nothing can reach it then), and remove it from
your agent (`claude mcp remove ctnext`).

What an agent can do: read your profiles and pages; set the name, colour, icon and action
of keys, knobs, buttons and the wheel; add a page or a profile.

What it cannot do: press anything, remove a page or a profile, or read passwords and
tokens (those are in the keychain, not in the profiles).

An action that starts an app, a command, a script or a link, types text in a macro, or
works through a plug-in is shown to you in CTnext first: you allow or refuse it. Every
change can be undone with ⌘Z in CTnext's window, and CTnext keeps a backup of your
settings before an agent's first change.

Only programs you run on this Mac can reach CTnext this way; nothing is opened to the
network. This part is new and has been tried with Claude Code only, so tell us how it
goes with your agent.

## Building it yourself

You need the Rust toolchain (`rustup`, or `brew install rust`) and Apple's command line
tools.

```sh
cd app
./bundle.sh          # builds, signs and installs CTnext.app, then starts it
./test.sh            # all checks; needs cargo-audit, and lua for the Lightroom tests
```

`./bundle.sh --dmg` makes the disk image of a release in `app/dist/`, and
`./bundle.sh --dmg-intel` the one for Intel Macs (that one needs `rustup` with the target
`x86_64-apple-darwin`).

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
