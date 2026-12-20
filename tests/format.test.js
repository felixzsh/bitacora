// Plain node tests for js/Format.js: `node tests/format.test.js`
const assert = require("node:assert")
const Format = require("../js/Format.js")

assert.strictEqual(Format.duration(0), "0m")
assert.strictEqual(Format.duration(42), "42s")
assert.strictEqual(Format.duration(125), "2m")
assert.strictEqual(Format.duration(3720), "1h 2m")
assert.strictEqual(Format.duration(7200), "2h")
assert.strictEqual(Format.duration(125, function (v) { return "[" + v + "]" }), "[2]m")

assert.strictEqual(Format.validColor("#7aa2f7"), true)
assert.strictEqual(Format.validColor("#abc"), true)
assert.strictEqual(Format.validColor("red"), false)
assert.strictEqual(Format.validColor("#12345"), false)

assert.strictEqual(Format.safeText("<b>code</b>"), "bcode/b")
assert.strictEqual(Format.safeText("a\nb"), "a b")
assert.strictEqual(Format.safeText("abcdef", 4), "abc…")

const apps = [
  { app: "a", seconds: 10 },
  { app: "b", seconds: 5 },
  { app: "c", seconds: 1 },
]
assert.strictEqual(Format.topApps(apps, 2).length, 2)
assert.strictEqual(Format.restAppsSeconds(apps, 2), 1)
assert.strictEqual(Format.restAppsSeconds(apps, 5), 0)
assert.strictEqual(Format.maxSeconds(apps), 10)
assert.strictEqual(Format.maxSeconds([{ total_seconds: 7 }]), 7)
assert.strictEqual(Format.hourLabel(9), "09:00")
assert.strictEqual(Format.hourLabel(14), "14:00")
assert.strictEqual(Format.hourShort(9), "09")
assert.strictEqual(Format.hourShort(14), "14")
assert.strictEqual(Format.dayOfMonth("2026-12-05"), 5)
assert.strictEqual(Format.monthLabel("2026-12-20", "en-US"), "December 2026")
assert.match(Format.dateLabel("2026-12-20", "en-US", true), /2026/)
assert.doesNotMatch(Format.dateLabel("2026-12-20", "en-US"), /2026/)

console.log("format.test.js: ok")
