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
const VERSION = 1;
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
    waiting.add(command.control, command.step);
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
        await turn(next.control, next.step);
      } catch (e) {
        tell(e && e.message ? e.message : String(e));
      }
    }
  } finally {
    busy = false;
  }
}

async function selectedClips() {
  if (!ppro) throw new Error("This Premiere Pro has no UXP for plug-ins (version 25.6 or newer is needed)");
  const project = await ppro.Project.getActiveProject();
  if (!project) throw new Error("Open a project in Premiere Pro first");
  const sequence = await project.getActiveSequence();
  if (!sequence) throw new Error("Open a sequence first");
  const selection = await sequence.getSelection();
  const items = selection ? await selection.getTrackItems() : [];
  const clips = (items || []).filter((i) => i instanceof ppro.VideoClipTrackItem);
  if (!clips.length) throw new Error("Select a clip in the timeline first");
  return { project, clips };
}

async function effectsOf(clip) {
  const chain = await clip.getComponentChain();
  const out = [];
  const count = chain.getComponentCount();
  for (let i = 0; i < count && i < 100; i++) {
    const component = chain.getComponentAtIndex(i);
    out.push({ component, matchName: await component.getMatchName(), displayName: await component.getDisplayName() });
  }
  return out;
}

function settingNames(component) {
  const names = [];
  const count = component.getParamCount();
  for (let i = 0; i < count && i < 500; i++) names.push(component.getParam(i).displayName);
  return names;
}

async function turn(control, step) {
  const def = L.CONTROLS[control];
  const { project, clips } = await selectedClips();
  for (const clip of clips) {
    const effects = await effectsOf(clip);
    const at = L.findEffect(effects, def.effect);
    if (at < 0) {
      throw new Error(def.effect === "lumetri" ? "Put Lumetri Color on the clip first" : "The clip has no " + L.EFFECTS[def.effect].shown + " effect");
    }
    const component = effects[at].component;
    const index = L.findSetting(settingNames(component), def);
    if (index < 0) throw new Error("\"" + def.name + "\" was not found in " + effects[at].displayName + " (Report for CTnext lists what is there)");
    const param = component.getParam(index);
    // Keyframes: which time a keyframe is at is not checked yet, so the value of a
    // keyframed setting is left alone rather than changed in the wrong place.
    if (param.isTimeVarying()) throw new Error(def.name + " has keyframes: CTnext can't change it yet");
    const start = await param.getStartValue();
    const current = start && start.value !== undefined ? start.value.value : undefined;
    await setValue(project, param, L.nextValue(def, current, step));
  }
}

async function setValue(project, param, value) {
  for (let attempt = 0; ; attempt++) {
    try {
      let done = false;
      // (since Premiere 26.3 an action must be made inside lockedAccess)
      project.lockedAccess(() => {
        const key = param.createKeyframe(Array.isArray(value) ? new ppro.PointF(value[0], value[1]) : value);
        done = project.executeTransaction((actions) => {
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
  try {
    const { clips } = await selectedClips();
    const effects = await effectsOf(clips[0]);
    for (const e of effects) {
      lines.push("Effect: " + e.displayName + " [" + e.matchName + "]");
      const count = e.component.getParamCount();
      for (let i = 0; i < count && i < 500; i++) {
        const p = e.component.getParam(i);
        let value = "?";
        try {
          const start = await p.getStartValue();
          value = JSON.stringify(start && start.value !== undefined ? start.value.value : start);
        } catch (err) {
          value = "(" + (err && err.message ? err.message : err) + ")";
        }
        lines.push("  " + i + ": " + p.displayName + " = " + String(value).slice(0, 80) + (p.isTimeVarying() ? " (keyframes)" : ""));
      }
    }
  } catch (e) {
    lines.push("Report failed: " + (e && e.message ? e.message : e));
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

document.addEventListener("DOMContentLoaded", () => {
  const button = document.getElementById("report");
  if (button) button.addEventListener("click", report);
});
connect();
