// Plain node tests for js/Insights.js: `node tests/insights.test.js`

const assert = require("assert")
const Insights = require("../js/Insights.js")

const pool = []
for (let i = 0; i < 10; ++i)
  pool.push({ key: "k" + i, value: i })
const originalOrder = pool.map((card) => card.key)

let seed = 12345
const rng = () => {
  seed = (seed * 1103515245 + 12345) % 2147483648
  return seed / 2147483648
}

const first = Insights.pick(pool, 3, [], rng)
assert.strictEqual(first.length, 3)
assert.strictEqual(new Set(first.map((card) => card.key)).size, 3)
assert.deepStrictEqual(pool.map((card) => card.key), originalOrder)

const second = Insights.pick(pool, 3,
  first.map((card) => card.key), rng)
assert.strictEqual(second.length, 3)
assert.strictEqual(new Set(second.map((card) => card.key)).size, 3)
for (const card of second)
  assert.ok(!first.some((oldCard) => oldCard.key === card.key))

// Small pool: may include previous keys, but still returns distinct cards.
const small = [
  { key: "a" }, { key: "b" }, { key: "c" }, { key: "d" },
]
const smallPick = Insights.pick(small, 3, ["a", "b", "c"], () => 0.4)
assert.strictEqual(smallPick.length, 3)
assert.strictEqual(new Set(smallPick.map((card) => card.key)).size, 3)

// Fewer entries than requested.
const tiny = Insights.pick(pool.slice(0, 2), 3, [], () => 0.1)
assert.strictEqual(tiny.length, 2)
assert.strictEqual(new Set(tiny.map((card) => card.key)).size, 2)

assert.deepStrictEqual(Insights.pick([], 3, [], rng), [])
assert.deepStrictEqual(Insights.pick(pool, 0, [], rng), [])

console.log("insights.test.js: ok")
