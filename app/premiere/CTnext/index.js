"use strict";
// CTnext's link inside Premiere Pro (a UXP plug-in). It connects to CTnext on this Mac
// (CTnext listens on 127.0.0.1 only), takes "turn this control so many notches" and
// does that to the selected clips. What goes wrong is sent back to CTnext's log.
//
// Written from Adobe's documentation and samples, without a Premiere to try it on:
// "Report for CTnext" lists what Premiere shows of the selected clip, so the names
// and units in logic.js can be checked on a real Premiere.

const L = require("./logic.js");

// The link's own version: CTnext says when it expects a newer one.
const VERSION = 6;
// CTnext's port (the same number is in CTnext's premiere_link.rs).
const ADDRESS = "ws://127.0.0.1:47391";

let ppro = null;
try {
  ppro = require("premierepro");
} catch (e) {
  ppro = null;
}

const waiting = new L.Waiting();
let socket = null;
let busy = false;
let retryIn = 1000;

function show(text) {
  const el = document.getElementById("status");
  if (el) el.textContent = text;
}

function send(message) {
  try {
    if (socket && socket.readyState === 1) socket.send(JSON.stringify(message));
  } catch (e) {
    // (a full or closed socket closes itself; the next connect starts anew)
  }
}

// What CTnext's log needs to see what went wrong: an error of our own (Said: the user
// can do something about it) goes as it is; any other comes from Premiere and is sent
// with what the panel was doing at that moment (`doing`).
class Said extends Error {}
let doing = "";
function explain(e) {
  const text = e && e.message ? e.message : String(e);
  if (e instanceof Said) return text;
  return "Premiere error (" + (doing || "starting") + "): " + text;
}

function tell(text) {
  show(text);
  send({ type: "error", text: String(text).slice(0, 500) });
}

function connect() {
  try {
    socket = new WebSocket(ADDRESS);
  } catch (e) {
    show("CTnext not reached: " + e);
    return later();
  }
  socket.onopen = () => {
    retryIn = 1000;
    let premiere = "";
    try {
      premiere = require("uxp").host.version || "";
    } catch (e) {
      premiere = "";
    }
    send({ type: "hello", version: VERSION, premiere: String(premiere).slice(0, 40) });
    show("Connected to CTnext");
  };
  socket.onmessage = (event) => {
    const command = L.parseCommand(event.data);
    if (!command) return;
    waiting.add(command.control, command.step, Date.now());
    work();
  };
  socket.onclose = () => {
    socket = null;
    show("Waiting for CTnext…");
    later();
  };
  socket.onerror = () => {
    // (onclose follows and tries again)
  };
}

function later() {
  setTimeout(connect, retryIn);
  retryIn = Math.min(retryIn * 2, 5000);
}

// One turn at a time; turns that come in meanwhile wait and add up.
async function work() {
  if (busy) return;
  busy = true;
  try {
    let next;
    while ((next = waiting.take())) {
      try {
        const at = waiting.arrived(next.control);
        const value = await inTime(turn(next.control, next.step));
        // (what it became, so CTnext's log shows that a turn arrived and worked)
        // and how long it took from when it was asked (CTnext's log says so when slow)
        const ms = at === undefined ? 0 : Math.max(0, Math.min(600000, Date.now() - at));
        send({ type: "done", control: next.control, value: JSON.stringify(value === undefined ? null : value).slice(0, 60), ms });
        show(next.control + " = " + JSON.stringify(value));
      } catch (e) {
        tell(explain(e));
      }
    }
  } finally {
    busy = false;
  }
}

// A turn that Premiere never answers must not stay unseen: after 8 seconds it is
// reported (the turn itself is left to end on its own).
function inTime(promise) {
  let timer;
  const late = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error("no answer within 8 seconds")), 8000);
  });
  return Promise.race([promise, late]).finally(() => clearTimeout(timer));
}

// Whether a track item is one of Premiere's classes (false when that class is missing
// or the check itself fails).
function isA(item, name) {
  try {
    return typeof ppro[name] === "function" && item instanceof ppro[name];
  } catch (e) {
    return false;
  }
}

// What the active sequence's selection holds: its track items, as Premiere gives them.
async function selectedItems() {
  if (!ppro) throw new Said("This Premiere Pro has no UXP for plug-ins (version 25.6 or newer is needed)");
  doing = "reading the selection";
  const project = await ppro.Project.getActiveProject();
  if (!project) throw new Said("Open a project in Premiere Pro first");
  const sequence = await project.getActiveSequence();
  if (!sequence) throw new Said("Open a sequence first");
  const selection = await sequence.getSelection();
  const items = selection ? await selection.getTrackItems() : [];
  return { project, items: Array.isArray(items) ? items.slice(0, 500) : [] };
}

// The selected clips a control is tried on (see logic.js pickClips): { clip, sure }.
async function selectedClips() {
  const { project, items } = await selectedItems();
  const facts = items.map((i) => ({
    video: isA(i, "VideoClipTrackItem"),
    audio: isA(i, "AudioClipTrackItem"),
    effects: !!i && typeof i.getComponentChain === "function",
  }));
  const clips = L.pickClips(facts).map((p) => ({ clip: items[p.index], sure: p.sure }));
  if (!clips.length) throw new Said(items.length ? "The selection has no video clip" : "Select a clip in the timeline first");
  return { project, clips };
}

// Runs `f` while Premiere holds the project still. Adobe's sample and a controller
// plug-in tried on real consoles both read effects and settings, and make changes,
// only inside this; a Premiere without it runs `f` as it is.
function locked(project, f) {
  if (typeof project.lockedAccess === "function") project.lockedAccess(f);
  else f();
}

// The clip's effects, each with its settings (taken while the project is held still;
// their names, which Premiere gives later, after that).
async function effectsOf(project, clip) {
  doing = "reading the clip's effects";
  const chain = await clip.getComponentChain();
  const out = [];
  locked(project, () => {
    const count = chain.getComponentCount();
    for (let i = 0; i < count && i < 100; i++) {
      const component = chain.getComponentAtIndex(i);
      const params = [];
      const settings = component.getParamCount();
      for (let p = 0; p < settings && p < 500; p++) params.push(component.getParam(p));
      out.push({ component, params });
    }
  });
  for (const e of out) {
    e.matchName = String(await e.component.getMatchName());
    e.displayName = String(await e.component.getDisplayName());
  }
  return out;
}

function settingNames(effect) {
  return effect.params.map((p) => p.displayName);
}

async function turn(control, step) {
  const def = L.CONTROLS[control];
  const { project, clips } = await selectedClips();
  const missing = () => new Said(def.effect === "lumetri" ? "Put Lumetri Color on the clip first" : "The clip has no " + L.EFFECTS[def.effect].shown + " effect");
  let changed = 0;
  let last;
  for (const { clip, sure } of clips) {
    const effects = await effectsOf(project, clip);
    const at = L.locate(
      effects.map((e) => ({ matchName: e.matchName, displayName: e.displayName, names: settingNames(e) })),
      def,
    );
    if (at.effect < 0) {
      // (an item of unknown kind without it may be a sound clip: passed over)
      if (sure) throw missing();
      continue;
    }
    if (at.setting < 0) throw new Said("\"" + def.name + "\" was not found in " + effects[at.effect].displayName + " (Report for CTnext lists what is there)");
    const param = effects[at.effect].params[at.setting];
    // Keyframes: which time a keyframe is at is not checked yet, so the value of a
    // keyframed setting is left alone rather than changed in the wrong place.
    // (awaited: whether Premiere answers this at once or later differs per source)
    doing = "reading " + def.name;
    if (await param.isTimeVarying()) throw new Said(def.name + " has keyframes: CTnext can't change it yet");
    const current = L.valueOf(await param.getStartValue());
    let next;
    try {
      next = L.nextValue(def, current, step);
    } catch (e) {
      // (with what Premiere gave, so the log shows its shape)
      throw new Said(e.message + ": " + String(JSON.stringify(current)).slice(0, 80));
    }
    doing = "changing " + def.name;
    await setValue(project, param, next);
    // (of a point: the side this control moves, which is what the console shows)
    last = def.axis !== undefined && Array.isArray(next) ? Number(next[def.axis].toFixed(4)) : next;
    changed++;
  }
  if (!changed) throw missing();
  return last;
}

// A point as Premiere takes it in a keyframe: which shape that is, is not in Adobe's
// reference, so the likely ones are tried and the last is the plain pair.
function makePoint(x, y) {
  if (ppro.PointF) {
    try {
      if (typeof ppro.PointF.create === "function") return ppro.PointF.create(x, y);
    } catch (e) {
      // (the next shape)
    }
    try {
      return new ppro.PointF(x, y);
    } catch (e) {
      // (the next shape)
    }
  }
  return [x, y];
}

async function setValue(project, param, value) {
  for (let attempt = 0; ; attempt++) {
    try {
      let done = false;
      // (an action must be made inside the transaction, with the project held still)
      locked(project, () => {
        done = project.executeTransaction((actions) => {
          const key = param.createKeyframe(Array.isArray(value) ? makePoint(value[0], value[1]) : value);
          actions.addAction(param.createSetValueAction(key, true));
        }, "CTnext");
      });
      if (done) return;
      throw new Error("Premiere did not take the change");
    } catch (e) {
      // (Premiere's passing "no longer valid" while it is busy: a moment later it works)
      if (!L.isPassing(e) || attempt >= 2) throw e;
      await new Promise((r) => setTimeout(r, 80 * (attempt + 1)));
    }
  }
}

// What Premiere shows of the first selected clip: each effect with its settings and
// their values, for checking logic.js against a real Premiere.
async function report() {
  const lines = [];
  // (first what the selection holds, as Premiere gives it: to see why a clip is missed)
  try {
    const { items } = await selectedItems();
    lines.push("Selected: " + items.length + " item(s)");
    for (const i of items.slice(0, 20)) {
      let kind = "?";
      try {
        kind = String(await i.getType());
      } catch (err) {
        kind = "(" + (err && err.message ? err.message : err) + ")";
      }
      const shape = i && i.constructor && i.constructor.name ? i.constructor.name : typeof i;
      lines.push("  " + String(shape).slice(0, 40) + ": video " + isA(i, "VideoClipTrackItem") + ", audio " + isA(i, "AudioClipTrackItem") + ", type " + kind.slice(0, 80) + ", effects " + (!!i && typeof i.getComponentChain === "function"));
    }
  } catch (e) {
    lines.push("Selection not read: " + explain(e));
  }
  try {
    const { project, clips } = await selectedClips();
    const effects = await effectsOf(project, clips[0].clip);
    for (const e of effects) {
      lines.push("Effect: " + e.displayName + " [" + e.matchName + "]");
      for (let i = 0; i < e.params.length; i++) {
        const p = e.params[i];
        let value = "?";
        let keyframes = "";
        try {
          const start = await p.getStartValue();
          const v = L.valueOf(start);
          value = JSON.stringify(v === undefined ? start : v);
        } catch (err) {
          value = "(" + (err && err.message ? err.message : err) + ")";
        }
        try {
          keyframes = (await p.isTimeVarying()) ? " (keyframes)" : "";
        } catch (err) {
          keyframes = " (keyframes not read)";
        }
        lines.push("  " + i + ": " + p.displayName + " = " + String(value).slice(0, 80) + keyframes);
      }
    }
  } catch (e) {
    lines.push("Report failed: " + explain(e));
  }
  const text = lines.join("\n").slice(0, 60000);
  send({ type: "report", text });
  show(socket ? "Report sent to CTnext's log" : "CTnext not connected: report not sent");
}

try {
  require("uxp").entrypoints.setup({ panels: { ctnext: { show() {} } } });
} catch (e) {
  // (an older Premiere sets the panel up from the manifest alone)
}

// What goes wrong outside a turn (while starting, in a handler) is reported too.
try {
  if (typeof window !== "undefined" && window.addEventListener) {
    window.addEventListener("error", (e) => tell("Panel error: " + (e && e.message ? e.message : e)));
    window.addEventListener("unhandledrejection", (e) => tell("Panel error: " + (e && e.reason && e.reason.message ? e.reason.message : e && e.reason)));
  }
} catch (e) {
  // (a Premiere without these events)
}

document.addEventListener("DOMContentLoaded", () => {
  const button = document.getElementById("report");
  if (button) button.addEventListener("click", report);
});
connect();

// (for the tests, which run this file outside Premiere)
if (typeof module !== "undefined" && module.exports) module.exports = { report };
