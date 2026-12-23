// Rotating insight-card selection for Focustime.
// Keeps the three visible cards distinct and avoids repeating the previous set
// whenever the pool is large enough.

function pick(pool, count, previousKeys, rng) {
  var list = pool || []
  if (count <= 0 || list.length === 0)
    return []
  rng = rng || Math.random
  var prev = {}
  var previous = previousKeys || []
  for (var i = 0; i < previous.length; ++i)
    prev[String(previous[i])] = true
  var fresh = []
  for (i = 0; i < list.length; ++i) {
    if (!prev[String(list[i].key)])
      fresh.push(list[i])
  }
  var source = fresh.length >= count ? fresh : list.slice()
  var shuffled = source.slice()
  for (i = shuffled.length - 1; i > 0; --i) {
    var j = Math.floor(rng() * (i + 1))
    var tmp = shuffled[i]
    shuffled[i] = shuffled[j]
    shuffled[j] = tmp
  }
  return shuffled.slice(0, Math.min(count, shuffled.length))
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = {
    pick: pick,
  }
}
