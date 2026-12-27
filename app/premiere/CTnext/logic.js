"use strict";
// The part of CTnext's Premiere Pro link that needs no Premiere: what each control
// changes, the next value of a turn, finding an effect and a setting by name, and
// gathering turns that come in faster than Premiere takes them. `test_logic.js`
// tests it with node; `index.js` uses it inside Premiere.
//
// The control names are those of the original Loupedeck profiles ("motionScale",
// "Lumetri.Basic.Exposure"), so an imported profile's knobs fit them as they are.
//
// NOT CHECKED IN PREMIERE YET (no Premiere on the machine this was written on): the
// settings' names, the order in which Lumetri repeats a name, and the units Premiere
// gives back (the panel's "Report for CTnext" lists them). Position is known to be
// 0..1 of the frame (Adobe's answer on its developer forum). The ranges of Lumetri's
// basic sliders are the ones another controller's plug-in found on a real Premiere
// (wider than the sliders show: -7..7 for exposure, -150..150 for the tone sliders).

// effect: which effect of the clip (see EFFECTS); name: the setting's English name in
// that effect; or: where the setting is when the clip has no such effect (Premiere 27
// has the four crop sides in Motion, as "Crop Left"…: seen in a user's report); nth: which one when the effect has more of that name (0 = the first);
// axis: 0/1 for the x or y of a point; step: one notch of a knob; reset: its value
// after a press; min/max: its range.
const CONTROLS = {
  motionPositionX: { effect: "motion", name: "Position", axis: 0, step: 0.002, reset: 0.5, min: -10, max: 10 },
  motionPositionY: { effect: "motion", name: "Position", axis: 1, step: 0.002, reset: 0.5, min: -10, max: 10 },
  motionScale: { effect: "motion", name: "Scale", step: 1, reset: 100, min: 0, max: 10000 },
  opacityOpacity: { effect: "opacity", name: "Opacity", step: 1, reset: 100, min: 0, max: 100 },
  cropLeft: { effect: "crop", name: "Left", or: { effect: "motion", name: "Crop Left" }, step: 0.5, reset: 0, min: 0, max: 100 },
  cropTop: { effect: "crop", name: "Top", or: { effect: "motion", name: "Crop Top" }, step: 0.5, reset: 0, min: 0, max: 100 },
  cropRight: { effect: "crop", name: "Right", or: { effect: "motion", name: "Crop Right" }, step: 0.5, reset: 0, min: 0, max: 100 },
  cropBottom: { effect: "crop", name: "Bottom", or: { effect: "motion", name: "Crop Bottom" }, step: 0.5, reset: 0, min: 0, max: 100 },
  cropEdgeFeather: { effect: "crop", name: "Edge Feather", step: 1, reset: 0, min: 0, max: 1000 },
  "Lumetri.Basic.Exposure": { effect: "lumetri", name: "Exposure", step: 0.1, reset: 0, min: -7, max: 7 },
  "Lumetri.Basic.Contrast": { effect: "lumetri", name: "Contrast", step: 1, reset: 0, min: -150, max: 150 },
  "Lumetri.Basic.Highlights": { effect: "lumetri", name: "Highlights", step: 1, reset: 0, min: -150, max: 150 },
  "Lumetri.Basic.Shadows": { effect: "lumetri", name: "Shadows", step: 1, reset: 0, min: -150, max: 150 },
  "Lumetri.Basic.Whites": { effect: "lumetri", name: "Whites", step: 1, reset: 0, min: -150, max: 150 },
  "Lumetri.Basic.Blacks": { effect: "lumetri", name: "Blacks", step: 1, reset: 0, min: -150, max: 150 },
  "Lumetri.Basic.Temperature": { effect: "lumetri", name: "Temperature", step: 1, reset: 0, min: -100, max: 100 },
  "Lumetri.Basic.Tint": { effect: "lumetri", name: "Tint", step: 1, reset: 0, min: -100, max: 100 },
  "Lumetri.Basic.Saturation": { effect: "lumetri", name: "Saturation", step: 1, reset: 100, min: 0, max: 300 },
  "Lumetri.Creative.FadedFilm": { effect: "lumetri", name: "Faded Film", step: 1, reset: 0, min: 0, max: 100 },
  "Lumetri.Creative.Sharpen": { effect: "lumetri", name: "Sharpen", step: 1, reset: 0, min: -100, max: 100 },
  "Lumetri.Creative.Intensity": { effect: "lumetri", name: "Intensity", step: 1, reset: 100, min: 0, max: 200 },
  "Lumetri.Creative.Vibrance": { effect: "lumetri", name: "Vibrance", step: 1, reset: 0, min: -100, max: 100 },
  "Lumetri.Creative.Saturation": { effect: "lumetri", name: "Saturation", nth: 1, step: 1, reset: 100, min: 0, max: 200 },
  "Lumetri.Creative.TintBalance": { effect: "lumetri", name: "Tint Balance", step: 1, reset: 0, min: -100, max: 100 },
  "Lumetri.HSLSecondary.Key.Denoise": { effect: "lumetri", name: "Denoise", step: 1, reset: 0, min: 0, max: 100 },
  "Lumetri.HSLSecondary.Key.Blur": { effect: "lumetri", name: "Blur", step: 1, reset: 0, min: 0, max: 100 },
  "Lumetri.HSLSecondary.Temperature": { effect: "lumetri", name: "Temperature", nth: 1, step: 1, reset: 0, min: -100, max: 100 },
  "Lumetri.HSLSecondary.Tint": { effect: "lumetri", name: "Tint", nth: 1, step: 1, reset: 0, min: -100, max: 100 },
  "Lumetri.HSLSecondary.Contrast": { effect: "lumetri", name: "Contrast", nth: 1, step: 1, reset: 0, min: -100, max: 100 },
  "Lumetri.HSLSecondary.Sharpen": { effect: "lumetri", name: "Sharpen", nth: 1, step: 1, reset: 0, min: -100, max: 100 },
};

// The effects, by Premiere's fixed name (matchName) or the English one it shows.
const EFFECTS = {
  motion: { match: ["AE.ADBE Motion"], shown: "Motion" },
  opacity: { match: ["AE.ADBE Opacity"], shown: "Opacity" },
  crop: { match: ["AE.ADBE Crop"], shown: "Crop" },
  lumetri: { match: ["AE.ADBE Lumetri"], shown: "Lumetri Color" },
};

// The most notches one message may turn (CTnext sends at most this too).
const MAX_STEP = 100;

// A message of CTnext, checked: { control, step } or null for anything else.
function parseCommand(text) {
  if (typeof text !== "string" || text.length > 1000) return null;
  let m;
  try {
    m = JSON.parse(text);
  } catch (e) {
    return null;
  }
  if (!m || m.type !== "turn" || typeof m.control !== "string") return null;
  if (!Object.prototype.hasOwnProperty.call(CONTROLS, m.control)) return null;
  if (!Number.isInteger(m.step) || Math.abs(m.step) > MAX_STEP) return null;
  return { control: m.control, step: m.step };
}

// A point as Premiere may give it ([x, y] or {x, y}) as [x, y]; null when it is none.
function asPoint(v) {
  if (Array.isArray(v) && v.length >= 2 && Number.isFinite(v[0]) && Number.isFinite(v[1])) return [v[0], v[1]];
  if (v && Number.isFinite(v.x) && Number.isFinite(v.y)) return [v.x, v.y];
  return null;
}

// The value in what Premiere gives for a setting (a keyframe whose value holds the
// value, or holds it directly): undefined when there is none.
function valueOf(start) {
  if (!start || start.value === undefined || start.value === null) return undefined;
  const v = start.value;
  if (typeof v === "object" && !Array.isArray(v) && v.value !== undefined) return v.value;
  return v;
}

function clamp(n, def) {
  return Math.min(def.max, Math.max(def.min, n));
}

// The value after `step` notches (0: back to the reset value), from the current one.
// Throws when the current value is not what this control expects.
function nextValue(def, current, step) {
  if (def.axis !== undefined) {
    const p = asPoint(current);
    if (!p) throw new Error("Premiere gave no point for " + def.name);
    const out = p.slice();
    out[def.axis] = step === 0 ? def.reset : clamp(p[def.axis] + step * def.step, def);
    return out;
  }
  if (step === 0) return def.reset;
  if (typeof current !== "number" || !Number.isFinite(current)) throw new Error("Premiere gave no number for " + def.name);
  // (rounded to the step, so many small turns do not leave 0.30000000000000004)
  const decimals = Math.max(0, -Math.floor(Math.log10(def.step)) + 2);
  return Number(clamp(current + step * def.step, def).toFixed(decimals));
}

// The place of the effect in the clip's list of { matchName, displayName }, or -1.
function findEffect(effects, which) {
  // (own names only: "toString" is no effect)
  if (!Object.prototype.hasOwnProperty.call(EFFECTS, which)) return -1;
  const e = EFFECTS[which];
  const byMatch = effects.findIndex((c) => e.match.includes(c.matchName));
  if (byMatch >= 0) return byMatch;
  return effects.findIndex((c) => typeof c.displayName === "string" && c.displayName.toLowerCase() === e.shown.toLowerCase());
}

// Where a control's setting is on a clip: { effect, setting } (places in `effects`,
// each { matchName, displayName, names: its settings' names }), in the control's own
// effect or else in its `or` one. { effect: -1 } when the clip has neither effect,
// { effect, setting: -1 } when the effect is there without the setting.
function locate(effects, def) {
  let found = { effect: -1, setting: -1 };
  for (const place of [def, def.or]) {
    if (!place) continue;
    const effect = findEffect(effects, place.effect);
    if (effect < 0) continue;
    const setting = findSetting(effects[effect].names || [], { name: place.name, nth: place === def ? def.nth : 0 });
    if (setting >= 0) return { effect, setting };
    if (found.effect < 0) found = { effect, setting: -1 };
  }
  return found;
}

// The place of the setting among the effect's setting names, or -1.
function findSetting(names, def) {
  let seen = 0;
  for (let i = 0; i < names.length; i++) {
    if (typeof names[i] === "string" && names[i].trim().toLowerCase() === def.name.toLowerCase()) {
      if (seen === (def.nth || 0)) return i;
      seen++;
    }
  }
  return -1;
}

// Which selected track items a control is tried on, from what is known of each:
// { video, audio, effects } (whether it is one of Premiere's VideoClipTrackItem, one of
// its AudioClipTrackItem, and whether it has a list of effects). A video clip is
// "sure"; an item that is neither (Premiere's objects need not be instances of the
// classes it exports, which is not checked on a real Premiere yet) is tried too, but
// one without the effect is passed over then. Sound clips and items without effects
// never. Gives [{ index, sure }] in the order of the selection.
function pickClips(facts) {
  const out = [];
  (Array.isArray(facts) ? facts : []).forEach((f, index) => {
    if (!f || !f.effects || f.audio) return;
    out.push({ index, sure: !!f.video });
  });
  return out;
}

// Whether Premiere's error is the passing one of its newer versions ("The script
// object is no longer valid", while it is busy): worth a second try.
function isPassing(error) {
  const text = String(error && error.message ? error.message : error);
  return text.toLowerCase().includes("no longer valid");
}

// Turns that wait while Premiere is busy with the last one: those of one control add
// up, a press (step 0) replaces what was waiting for it, and a turn after a press
// comes after it. Kept in the order they came.
class Waiting {
  constructor() {
    this.items = [];
    this.since = {};
  }
  // When the turn of this control that is taken now came in (once; undefined when not told).
  arrived(control) {
    const at = this.since[control];
    delete this.since[control];
    return at;
  }
  // (`at`: when it came in; kept from the first of the turns taken together, so the
  // time a turn took counts from when it was asked)
  add(control, step, at) {
    if (at !== undefined && this.since[control] === undefined) this.since[control] = at;
    let there = null;
    for (const i of this.items) if (i.control === control) there = i;
    if (step === 0) {
      this.items = this.items.filter((i) => i.control !== control);
      this.items.push({ control, step });
    } else if (!there || there.step === 0) {
      this.items.push({ control, step });
    } else {
      there.step = Math.max(-MAX_STEP, Math.min(MAX_STEP, there.step + step));
      // (turned back to where it was: nothing to do, and a 0 would be a press)
      if (there.step === 0) this.items = this.items.filter((i) => i !== there);
    }
  }
  take() {
    return this.items.shift() || null;
  }
  get size() {
    return this.items.length;
  }
}

module.exports = { CONTROLS, EFFECTS, MAX_STEP, parseCommand, asPoint, valueOf, nextValue, findEffect, findSetting, locate, pickClips, isPassing, Waiting };
