// Plain node tests for js/Timeline.js: `node tests/timeline.test.js`

const assert = require("assert")
const Timeline = require("../js/Timeline.js")

function at(h, m) {
  return new Date(2026, 11, 20, h, m, 0, 0).getTime()
}

const segments = [
  { start_ms: at(9, 30), end_ms: at(10, 30),
    category: "AI>Coding Agents" },
  { start_ms: at(10, 15), end_ms: at(10, 30),
    category: "Browsing>General Web" },
  { start_ms: at(9, 0), end_ms: at(9, 10),
    category: "AI>Coding Agents" },
]
const categories = [
  { id: "AI>Coding Agents", label: "AI>Coding Agents", color: "#bb9af7" },
  { id: "Browsing>General Web", label: "Browsing>General Web",
    color: "#7dcfff" },
]

const model = Timeline.build(segments, categories, "")
assert.strictEqual(model.rows.length, 24)
assert.strictEqual(model.rows[9].label, "09")
assert.ok(Math.abs(model.rows[9].seconds - 2400) < 1e-9) // 10m + 30m
assert.ok(Math.abs(model.rows[10].seconds - 2700) < 1e-9) // 15m + 30m
assert.ok(Math.abs(model.total - 5100) < 1e-9)
assert.strictEqual(model.maxSeconds, 2700)
assert.strictEqual(model.rows[9].slices.length, 1)
assert.strictEqual(model.rows[9].slices[0].label, "AI › Coding Agents")
assert.strictEqual(model.rows[9].slices[0].color, "#bb9af7")
assert.ok(Math.abs(model.rows[9].slices[0].endFrac - 2400 / 2700) < 1e-9)
assert.strictEqual(model.rows[10].slices.length, 2)
assert.strictEqual(model.rows[10].slices[0].id, "AI>Coding Agents")
assert.strictEqual(model.rows[10].slices[0].seconds, 1800)
assert.strictEqual(model.rows[10].slices[1].id, "Browsing>General Web")
assert.ok(Math.abs(model.rows[10].slices[1].startFrac - 1800 / 2700) < 1e-9)
assert.ok(Math.abs(model.rows[10].slices[1].endFrac - 2700 / 2700) < 1e-9)

const filtered = Timeline.build(segments, categories, "AI")
assert.ok(Math.abs(filtered.rows[9].seconds - 2400) < 1e-9)
assert.ok(Math.abs(filtered.rows[10].seconds - 1800) < 1e-9)
assert.strictEqual(filtered.rows[10].slices.length, 1)
assert.strictEqual(filtered.rows[10].slices[0].id, "AI>Coding Agents")

const childFiltered = Timeline.build(segments, categories, "AI>Coding Agents")
assert.ok(Math.abs(childFiltered.total - 4200) < 1e-9)

// Hit testing is per category slice, not the whole hour row.
const geo = { width: 200, height: 244, label: 22, top: 2, bottom: 2 }
const hitHour9 = Timeline.sliceAt(model, 22 + 88, 2 + 9 * 10 + 5,
  geo.width, geo.height, geo.label, geo.top, geo.bottom)
assert.strictEqual(hitHour9.hour, 9)
assert.strictEqual(hitHour9.slice.id, "AI>Coding Agents")
const hitHour10Ai = Timeline.sliceAt(model, 22 + 44, 2 + 10 * 10 + 5,
  geo.width, geo.height, geo.label, geo.top, geo.bottom)
assert.strictEqual(hitHour10Ai.hour, 10)
assert.strictEqual(hitHour10Ai.slice.id, "AI>Coding Agents")
const hitHour10Web = Timeline.sliceAt(model, 22 + 150, 2 + 10 * 10 + 5,
  geo.width, geo.height, geo.label, geo.top, geo.bottom)
assert.strictEqual(hitHour10Web.slice.id, "Browsing>General Web")
assert.strictEqual(Timeline.sliceAt(model, 22 + 170, 2 + 9 * 10 + 5,
  geo.width, geo.height, geo.label, geo.top, geo.bottom), null)
assert.strictEqual(Timeline.sliceAt(model, 10, 2 + 9 * 10 + 5,
  geo.width, geo.height, geo.label, geo.top, geo.bottom), null)
assert.strictEqual(Timeline.sliceAt(model, 40, 2 + 0 * 10 + 5,
  geo.width, geo.height, geo.label, geo.top, geo.bottom), null)

const empty = Timeline.build([], categories, "")
assert.strictEqual(empty.total, 0)
assert.strictEqual(empty.maxSeconds, 0)
assert.strictEqual(empty.rows.length, 24)
assert.strictEqual(empty.rows[0].slices.length, 0)
assert.strictEqual(Timeline.hourLabel(3), "03")

// Unknown categories fall back to the supplied color and clean their id.
const fallback = Timeline.build(
  [{ start_ms: at(5, 0), end_ms: at(5, 30), category: "Unknown>Thing" }],
  [], "", "#123456")
assert.strictEqual(fallback.rows[5].slices[0].color, "#123456")
assert.strictEqual(fallback.rows[5].slices[0].label, "Unknown › Thing")

console.log("timeline.test.js: ok")
