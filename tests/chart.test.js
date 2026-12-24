// Plain node tests for js/Chart.js: `node tests/chart.test.js`

const assert = require("assert")
const Chart = require("../js/Chart.js")

const bar = {
  seconds: 3000,
  segments: [
    { id: "web", label: "Browsing>General", color: "#7dcfff", seconds: 1000 },
    { id: "dev", label: "Dev", color: "#bb9af7", seconds: 2000 },
  ],
}

assert.strictEqual(Chart.barValue(bar), 3000)
assert.ok(Chart.matchesFilter("Dev>Coding", "Dev"))
assert.ok(!Chart.matchesFilter("Web", "Dev"))

// Segments are sorted by duration and stack from the bottom up.
const parts = Chart.segments(bar, "#123456")
assert.strictEqual(parts.length, 2)
assert.strictEqual(parts[0].id, "dev")
assert.strictEqual(parts[0].color, "#bb9af7")
assert.strictEqual(parts[1].label, "Browsing › General")

const stacked = Chart.stack(bar, 6000, 72, "#123456")
assert.strictEqual(stacked.height, 36)
assert.strictEqual(stacked.segments.length, 2)
assert.strictEqual(stacked.segments[0].height, 24)
assert.strictEqual(stacked.segments[0].y, 48)
assert.strictEqual(stacked.segments[1].height, 12)
assert.strictEqual(stacked.segments[1].y, 36)

// Clicking inside a segment picks it; outside the colored bar is the
// whole-period target.
assert.strictEqual(Chart.hit(stacked.segments, 5, 60, 20), 0)
assert.strictEqual(Chart.hit(stacked.segments, 5, 40, 20), 1)
assert.strictEqual(Chart.hit(stacked.segments, 5, 10, 20), -1)
assert.strictEqual(Chart.hit(stacked.segments, -1, 60, 20), -1)
assert.strictEqual(Chart.hit(stacked.segments, 25, 60, 20), -1)

// A bar without a category breakdown falls back to one accent block.
const flat = Chart.stack({ seconds: 1000 }, 1000, 72, "#abcdef")
assert.strictEqual(flat.height, 72)
assert.strictEqual(flat.segments.length, 1)
assert.strictEqual(flat.segments[0].color, "#abcdef")
assert.strictEqual(flat.segments[0].height, 72)

// Empty/future bars have no colored area.
const empty = Chart.stack({ seconds: 0, is_future: true }, 1000, 72, "#fff")
assert.strictEqual(empty.height, 0)
assert.strictEqual(empty.segments.length, 0)

console.log("chart.test.js: ok")
