// Plain node tests for js/Insights.js: `node tests/insights.test.js`

const assert = require("assert")
const Insights = require("../js/Insights.js")

const pool = []
for (let i = 0; i < 8; ++i)
  pool.push({ key: "k" + i, value: i })
const originalOrder = pool.map((card) => card.key)

assert.strictEqual(Insights.pageCount(pool, 3), 3)
assert.strictEqual(Insights.pageCount(pool.slice(0, 3), 3), 1)
assert.strictEqual(Insights.pageCount([], 3), 0)
assert.strictEqual(Insights.pageCount(pool, 0), 0)

// Pages slice the pool in order and the last page holds the remainder.
assert.deepStrictEqual(
  Insights.page(pool, 0, 3).map((card) => card.key), ["k0", "k1", "k2"])
assert.deepStrictEqual(
  Insights.page(pool, 1, 3).map((card) => card.key), ["k3", "k4", "k5"])
assert.deepStrictEqual(
  Insights.page(pool, 2, 3).map((card) => card.key), ["k6", "k7"])
assert.deepStrictEqual(pool.map((card) => card.key), originalOrder)

// Out-of-range and negative indexes wrap around.
assert.deepStrictEqual(
  Insights.page(pool, 3, 3).map((card) => card.key), ["k0", "k1", "k2"])
assert.deepStrictEqual(
  Insights.page(pool, -1, 3).map((card) => card.key), ["k6", "k7"])

// Fewer entries than the page size.
assert.deepStrictEqual(
  Insights.page(pool.slice(0, 2), 0, 3).map((card) => card.key), ["k0", "k1"])

// Empty pool and invalid sizes.
assert.deepStrictEqual(Insights.page([], 0, 3), [])
assert.deepStrictEqual(Insights.page(pool, 0, 0), [])

// Shift moves one page and wraps; single page stays at 0.
assert.strictEqual(Insights.shift(0, 1, 3), 1)
assert.strictEqual(Insights.shift(2, 1, 3), 0)
assert.strictEqual(Insights.shift(0, -1, 3), 2)
assert.strictEqual(Insights.shift(3, -1, 1), 0)

console.log("insights.test.js: ok")
