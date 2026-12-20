// Plain node tests for js/Sunburst.js: `node tests/sunburst.test.js`

const assert = require("assert")
const Sunburst = require("../js/Sunburst.js")

const flat = Sunburst.build([
  { id: "AI>Assistant", label: "AI>Assistant", color: "#bb9af7", seconds: 70 },
  { id: "AI>Coding Agents", label: "AI>Coding Agents", color: "#bb9af7", seconds: 30 },
  { id: "Media>Video & Anime", label: "Media>Video & Anime", color: "#f7768e", seconds: 90 },
  { id: "Media>Games", label: "Media>Games", color: "#f7768e", seconds: 9 },
  { id: "Uncategorized", label: "Uncategorized", color: "#8a8a8a", seconds: 1 },
  { id: "Zero>Skip", label: "Zero>Skip", color: "#000000", seconds: 0 },
])
assert.strictEqual(flat.total, 200)
assert.deepStrictEqual(flat.parents.map(p => p.id), ["AI", "Media", "Uncategorized"])
assert.deepStrictEqual(flat.parents.map(p => p.seconds), [100, 99, 1])
assert.deepStrictEqual(flat.parents[0].children.map(c => c.childLabel),
  ["Assistant", "Coding Agents"])
assert.strictEqual(flat.parents[0].children[0].label, "AI › Assistant")
assert.strictEqual(flat.parents[0].color, "#bb9af7")
assert.strictEqual(flat.parents[2].children.length, 0)
assert.strictEqual(flat.parents[2].label, "Uncategorized")

// Fractions are contiguous for parents and children.
assert.strictEqual(flat.parents[0].startFrac, 0)
assert.strictEqual(flat.parents[0].endFrac, 0.5)
assert.strictEqual(flat.parents[1].startFrac, 0.5)
assert.ok(Math.abs(flat.parents[1].endFrac - 0.995) < 1e-9)
assert.strictEqual(flat.parents[2].endFrac, 1)
assert.strictEqual(flat.parents[0].children[0].startFrac, 0)
assert.ok(Math.abs(flat.parents[0].children[0].endFrac - 0.35) < 1e-9)
assert.ok(Math.abs(flat.parents[0].children[1].endFrac - 0.5) < 1e-9)

assert.strictEqual(Sunburst.find(flat, "AI").kind, "parent")
assert.strictEqual(Sunburst.find(flat, "AI>Coding Agents").label, "AI › Coding Agents")
assert.strictEqual(Sunburst.find(flat, "missing"), null)

assert.strictEqual(Sunburst.arcAt(flat, 0.1, "parent").id, "AI")
assert.strictEqual(Sunburst.arcAt(flat, 0.1, "child").id, "AI>Assistant")
assert.strictEqual(Sunburst.arcAt(flat, 0.4, "child").id, "AI>Coding Agents")
assert.strictEqual(Sunburst.arcAt(flat, 0.6, "child").id, "Media>Video & Anime")
assert.strictEqual(Sunburst.arcAt(flat, 0.997, "parent").id, "Uncategorized")
assert.strictEqual(Sunburst.arcAt(flat, 0.997, "child"), null)

assert.strictEqual(Sunburst.matchesFilter("AI>Coding Agents", "AI"), true)
assert.strictEqual(Sunburst.matchesFilter("AI>Coding Agents", "AI>Coding Agents"), true)
assert.strictEqual(Sunburst.matchesFilter("AI>Coding Agents", "AI>Coding"), false)
assert.strictEqual(Sunburst.matchesFilter("Media>Video & Anime", "AI"), false)
assert.strictEqual(Sunburst.matchesFilter("Uncategorized", "Uncategorized"), true)
assert.strictEqual(Sunburst.matchesFilter("AI", ""), false)

const legacy = Sunburst.build([
  { id: "development", label: "Development", color: "#7aa2f7", seconds: 10 },
])
assert.strictEqual(legacy.parents.length, 1)
assert.strictEqual(legacy.parents[0].label, "Development")
assert.strictEqual(legacy.parents[0].children.length, 0)

const empty = Sunburst.build([], "#123456")
assert.deepStrictEqual(empty, { parents: [], arcs: [], total: 0 })
assert.strictEqual(Sunburst.find(empty, "AI"), null)
assert.strictEqual(Sunburst.arcAt(empty, 0.5, "parent"), null)

console.log("sunburst.test.js: ok")
