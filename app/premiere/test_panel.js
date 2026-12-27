"use strict";
// The panel (index.js) run against a stand-in for Premiere: node app/premiere/test_panel.js
// The stand-in is strict where real Premiere plug-ins were seen to be: effects and
// settings can only be taken while the project is held still (lockedAccess), an action
// only inside a transaction, and "has keyframes" is answered later (a promise).
const assert = require("node:assert/strict");
const path = require("node:path");
const Module = require("node:module");

let held = false;
let inTransaction = false;
const mustBeHeld = (what) => {
  if (!held) throw new Error(what + " outside lockedAccess");
};

class PointF {
  constructor(x, y) {
    this.x = x;
    this.y = y;
  }
}
class VideoClipTrackItem {}
class AudioClipTrackItem {}

function setting(displayName, value, keyframed) {
  const s = {
    displayName,
    now: value,
    isTimeVarying: async () => !!keyframed,
    getStartValue: async () => ({ value: { value: s.now } }),
    createKeyframe: (v) => ({ v }),
    createSetValueAction: (key) => {
      if (!inTransaction) throw new Error("action made outside a transaction");
      return () => {
        s.now = key.v instanceof PointF ? [key.v.x, key.v.y] : key.v;
      };
    },
  };
  return s;
}

function effect(matchName, displayName, settings) {
  return {
    getMatchName: async () => matchName,
    getDisplayName: async () => displayName,
    getParamCount: () => (mustBeHeld("getParamCount"), settings.length),
    getParam: (i) => (mustBeHeld("getParam"), settings[i]),
  };
}

function clip(base, effects) {
  const c = Object.create(base.prototype);
  c.getType = async () => 1;
  c.getComponentChain = async () => ({
    getComponentCount: () => (mustBeHeld("getComponentCount"), effects.length),
    getComponentAtIndex: (i) => (mustBeHeld("getComponentAtIndex"), effects[i]),
  });
  return c;
}

let selected = [];
const project = {
  getActiveSequence: async () => ({ getSelection: async () => ({ getTrackItems: async () => selected }) }),
  lockedAccess: (f) => {
    held = true;
    try {
      f();
    } finally {
      held = false;
    }
  },
  executeTransaction: (build) => {
    mustBeHeld("executeTransaction");
    const actions = [];
    inTransaction = true;
    try {
      build({ addAction: (a) => actions.push(a) });
    } finally {
      inTransaction = false;
    }
    actions.forEach((a) => a());
    return true;
  },
};
const ppro = { Project: { getActiveProject: async () => project }, PointF, VideoClipTrackItem, AudioClipTrackItem };

// What the panel finds around it inside Premiere.
const sent = [];
let socket = null;
global.WebSocket = class {
  constructor() {
    socket = this;
    this.readyState = 1;
  }
  send(text) {
    sent.push(JSON.parse(text));
  }
};
global.document = { getElementById: () => null, addEventListener: () => {} };
const load = Module._load;
Module._load = function (name, ...rest) {
  if (name === "premierepro") return ppro;
  if (name === "uxp") return { host: { version: "27.0" }, entrypoints: { setup() {} } };
  return load.call(this, name, ...rest);
};
require(path.join(__dirname, "CTnext", "index.js"));

const settle = () => new Promise((r) => setTimeout(r, 20));
async function turn(control, step) {
  sent.length = 0;
  socket.onmessage({ data: JSON.stringify({ type: "turn", control, step }) });
  await settle();
  return sent.filter((m) => m.type === "error").map((m) => m.text);
}

(async () => {
  let failed = 0;
  async function test(name, f) {
    try {
      await f();
    } catch (e) {
      failed++;
      console.error("FAILED: " + name + "\n  " + e.message);
    }
  }

  const scale = setting("Scale", 100);
  const position = setting("Position", [0.5, 0.5]);
  const exposure = setting("Exposure", 0);
  const opacity = setting("Opacity", 100, true);
  const video = clip(VideoClipTrackItem, [
    effect("AE.ADBE Motion", "Motion", [position, scale]),
    effect("AE.ADBE Opacity", "Opacity", [opacity]),
    effect("AE.ADBE Lumetri", "Lumetri Color", [exposure]),
  ]);
  const level = setting("Level", 0);
  const sound = clip(AudioClipTrackItem, [effect("Volume", "Volume", [level])]);
  // (a clip Premiere hands over as neither of its classes)
  const plainScale = setting("Scale", 100);
  const plain = clip(Object, [effect("AE.ADBE Motion", "Motion", [plainScale])]);

  await test("a turn changes the setting of the selected video clip, and a press puts it back", async () => {
    selected = [video];
    assert.deepEqual(await turn("motionScale", 3), []);
    assert.equal(scale.now, 103);
    assert.deepEqual(await turn("motionScale", 0), []);
    assert.equal(scale.now, 100);
  });

  await test("a position turn moves one axis and keeps the other", async () => {
    selected = [video];
    assert.deepEqual(await turn("motionPositionX", 5), []);
    assert.ok(position.now[0] > 0.5);
    assert.equal(position.now[1], 0.5);
  });

  await test("a sound clip in the selection is left alone, a clip of unknown kind is turned", async () => {
    selected = [sound, plain];
    assert.deepEqual(await turn("motionScale", 2), []);
    assert.equal(plainScale.now, 102);
    assert.equal(level.now, 0);
  });

  await test("what cannot be done is said: nothing selected, only sound, keyframes, no such effect", async () => {
    selected = [];
    assert.deepEqual(await turn("motionScale", 1), ["Select a clip in the timeline first"]);
    selected = [sound];
    assert.deepEqual(await turn("motionScale", 1), ["The selection has no video clip"]);
    selected = [video];
    assert.match((await turn("opacityOpacity", 1))[0], /keyframes/);
    assert.equal(opacity.now, 100);
    assert.deepEqual(await turn("cropEdgeFeather", 1), ["The clip has no Crop effect"]);
  });

  await test("a turn that worked tells CTnext what the setting became", async () => {
    selected = [video];
    scale.now = 100;
    await turn("motionScale", 1);
    const done = sent.filter((m) => m.type === "done");
    // (how long it took is the clock's: a number, whatever it is)
    assert.ok(done.every((m) => Number.isFinite(m.ms) && m.ms >= 0));
    assert.deepEqual(done.map(({ ms, ...rest }) => rest), [{ type: "done", control: "motionScale", value: "101" }]);
  });

  await test("a position turn tells the side it moved, and a crop side in Motion is turned there", async () => {
    selected = [video];
    await turn("motionPositionY", 1);
    const done = sent.filter((m) => m.type === "done");
    assert.equal(done.length, 1);
    assert.equal(Number(done[0].value), position.now[1]);
    const cropLeft = setting("Crop Left", 0);
    selected = [clip(VideoClipTrackItem, [effect("AE.ADBE Motion", "Motion", [setting("Scale", 100), cropLeft])])];
    assert.deepEqual(await turn("cropLeft", 2), []);
    assert.equal(cropLeft.now, 1);
  });

  await test("an error of Premiere itself is told with what the panel was doing", async () => {
    const broken = clip(VideoClipTrackItem, []);
    broken.getComponentChain = async () => {
      throw new Error("Illegal Parameter type");
    };
    selected = [broken];
    assert.deepEqual(await turn("motionScale", 1), ["Premiere error (reading the clip's effects): Illegal Parameter type"]);
    const odd = setting("Scale", "wide");
    selected = [clip(VideoClipTrackItem, [effect("AE.ADBE Motion", "Motion", [odd])])];
    assert.deepEqual(await turn("motionScale", 1), ['Premiere gave no number for Scale: "wide"']);
  });

  await test("the report lists the selection and the clip's settings with their values", async () => {
    selected = [video];
    sent.length = 0;
    scale.now = 120;
    const lines = await reportLines();
    assert.ok(lines.some((l) => l.startsWith("Selected: 1 item")), lines.join("\n"));
    assert.ok(lines.some((l) => l.includes("Scale = 120")), lines.join("\n"));
    assert.ok(lines.some((l) => l.includes("Opacity = 100 (keyframes)")), lines.join("\n"));
  });

  async function reportLines() {
    // (the button's handler is the report; the stand-in document has no button, so
    // it is reached through the module's own export for tests)
    const { report } = require(path.join(__dirname, "CTnext", "index.js"));
    await report();
    const r = sent.find((m) => m.type === "report");
    return r ? r.text.split("\n") : [];
  }

  if (failed) process.exit(1);
  console.log("Premiere panel against a stand-in: all tests passed");
  process.exit(0);
})();
