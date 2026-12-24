"use strict";
// Tests of the Premiere link's logic (no Premiere needed): node app/premiere/test_logic.js
const assert = require("node:assert/strict");
const path = require("node:path");
const L = require(path.join(__dirname, "CTnext", "logic.js"));

let failed = 0;
function test(name, f) {
  try {
    f();
  } catch (e) {
    failed++;
    console.error("FAILED: " + name + "\n  " + e.message);
  }
}

test("a message of CTnext is taken only when it names a known control and a small whole step", () => {
  assert.deepEqual(L.parseCommand('{"type":"turn","control":"motionScale","step":-3}'), { control: "motionScale", step: -3 });
  for (const bad of [
    "",
    "{",
    "null",
    '{"type":"turn","control":"__proto__","step":1}',
    '{"type":"turn","control":"constructor","step":1}',
    '{"type":"turn","control":"motionScale","step":1.5}',
    '{"type":"turn","control":"motionScale","step":100000}',
    '{"type":"turn","control":"motionScale"}',
    '{"type":"other","control":"motionScale","step":1}',
    '{"type":"turn","control":"motionScale","step":1,"x":"' + "a".repeat(2000) + '"}',
  ]) {
    assert.equal(L.parseCommand(bad), null, bad.slice(0, 60));
  }
  assert.equal(L.parseCommand(42), null);
});

test("turning changes a number by its steps, within its range, and a press puts it back", () => {
  const scale = L.CONTROLS.motionScale;
  assert.ok(L.nextValue(scale, 100, 3) > 100);
  assert.ok(L.nextValue(scale, 100, -3) < 100);
  assert.equal(L.nextValue(scale, 0, -5), scale.min, "not below its range");
  assert.equal(L.nextValue(scale, 140, 0), scale.reset);
  const exposure = L.CONTROLS["Lumetri.Basic.Exposure"];
  let v = 0;
  for (let i = 0; i < 3; i++) v = L.nextValue(exposure, v, 1);
  assert.equal(v, 0.3, "many small steps add up without a rounding tail");
  assert.throws(() => L.nextValue(scale, "abc", 1));
  assert.throws(() => L.nextValue(scale, NaN, 1));
});

test("a position control moves only its own axis, in whatever shape Premiere gives the point", () => {
  const x = L.CONTROLS.motionPositionX;
  const y = L.CONTROLS.motionPositionY;
  const moved = L.nextValue(x, [0.5, 0.25], 1);
  assert.ok(moved[0] > 0.5);
  assert.equal(moved[1], 0.25, "the other axis stays");
  assert.deepEqual(L.nextValue(y, { x: 0.1, y: 0.9 }, 0), [0.1, y.reset]);
  assert.throws(() => L.nextValue(x, 0.5, 1), "a number is no point");
});

test("an effect is found by its fixed name before the shown one, and missing is -1", () => {
  const chain = [
    { matchName: "AE.ADBE Opacity", displayName: "Opacity" },
    { matchName: "something", displayName: "Motion" },
    { matchName: "AE.ADBE Lumetri", displayName: "Lumetri-Farbe" },
  ];
  assert.equal(L.findEffect(chain, "opacity"), 0);
  assert.equal(L.findEffect(chain, "motion"), 1, "by the shown name when the fixed one is not there");
  assert.equal(L.findEffect(chain, "lumetri"), 2, "by the fixed name in another language");
  assert.equal(L.findEffect(chain, "crop"), -1);
  assert.equal(L.findEffect(chain, "toString"), -1);
});

test("a setting whose name an effect repeats is found by which one it is", () => {
  const names = ["Exposure", "Contrast", "Saturation", "Faded Film", "Saturation", "Contrast"];
  assert.equal(L.findSetting(names, L.CONTROLS["Lumetri.Basic.Saturation"]), 2);
  assert.equal(L.findSetting(names, L.CONTROLS["Lumetri.Creative.Saturation"]), 4);
  assert.equal(L.findSetting(names, L.CONTROLS["Lumetri.HSLSecondary.Contrast"]), 5);
  assert.equal(L.findSetting(names, L.CONTROLS["Lumetri.HSLSecondary.Tint"]), -1);
  assert.equal(L.findSetting([null, 3, "exposure "], L.CONTROLS["Lumetri.Basic.Exposure"]), 2);
});

test("turns that wait add up per control, and a press is never lost or made by turning back", () => {
  const w = new L.Waiting();
  w.add("motionScale", 1);
  w.add("cropLeft", 2);
  w.add("motionScale", 1);
  assert.deepEqual(w.take(), { control: "motionScale", step: 2 });
  w.add("cropLeft", -2);
  assert.equal(w.size, 0, "turned back: nothing waits, and no press");
  w.add("opacityOpacity", 3);
  w.add("opacityOpacity", 0);
  w.add("opacityOpacity", -1);
  assert.deepEqual(w.take(), { control: "opacityOpacity", step: 0 });
  assert.deepEqual(w.take(), { control: "opacityOpacity", step: -1 });
  assert.equal(w.take(), null);
  for (let i = 0; i < 500; i++) w.add("motionScale", 1);
  assert.equal(w.take().step, L.MAX_STEP);
});

test("a control is tried on video clips and on items of unknown kind, never on sound clips", () => {
  const picked = L.pickClips([
    { video: true, audio: false, effects: true },
    { video: false, audio: true, effects: true },
    { video: false, audio: false, effects: true },
    { video: false, audio: false, effects: false },
    null,
  ]);
  assert.deepEqual(picked, [
    { index: 0, sure: true },
    { index: 2, sure: false },
  ]);
  assert.deepEqual(L.pickClips(undefined), []);
});

test("a setting's value is read from either shape Premiere may give it", () => {
  assert.equal(L.valueOf({ value: { value: 42 } }), 42);
  assert.equal(L.valueOf({ value: 42 }), 42);
  assert.deepEqual(L.valueOf({ value: { value: [0.5, 0.25] } }), [0.5, 0.25]);
  assert.deepEqual(L.valueOf({ value: { x: 0.5, y: 0.25 } }), { x: 0.5, y: 0.25 });
  assert.equal(L.valueOf({ value: { value: 0 } }), 0);
  for (const none of [null, undefined, {}, { value: null }]) assert.equal(L.valueOf(none), undefined);
});

test("a crop side is found in the Crop effect, and in Motion when the clip has none", () => {
  const motion = { matchName: "AE.ADBE Motion", displayName: "Motion", names: ["Position", "Scale", "Crop Left", "Crop Top"] };
  const crop = { matchName: "AE.ADBE Crop", displayName: "Crop", names: ["Left", "Top"] };
  assert.deepEqual(L.locate([motion], L.CONTROLS.cropTop), { effect: 0, setting: 3 });
  assert.deepEqual(L.locate([motion, crop], L.CONTROLS.cropTop), { effect: 1, setting: 1 });
  assert.deepEqual(L.locate([motion], L.CONTROLS.motionScale), { effect: 0, setting: 1 });
  assert.deepEqual(L.locate([crop], L.CONTROLS.motionScale), { effect: -1, setting: -1 });
  const old = { matchName: "AE.ADBE Motion", displayName: "Motion", names: ["Position"] };
  assert.equal(L.locate([old], L.CONTROLS.cropTop).setting, -1);
});

test("only Premiere's passing error is tried again", () => {
  assert.ok(L.isPassing(new Error("The script object is no longer valid")));
  assert.ok(!L.isPassing(new Error("Illegal Parameter type")));
  assert.ok(!L.isPassing(undefined));
});

if (failed) {
  console.error(failed + " test(s) failed");
  process.exit(1);
}
console.log("Premiere link logic: all tests passed");
