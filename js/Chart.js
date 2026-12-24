// Stacked category bars for the Focustime chart.

function cleanLabel(label, id) {
  var text = String(label || id || "")
  return text.replace(/>/g, " › ").trim()
}

function matchesFilter(id, filter) {
  if (!filter) return false
  var value = String(id || "")
  var target = String(filter)
  return value === target || value.indexOf(target + ">") === 0
}

function barValue(bar) {
  if (!bar) return 0
  return Number(bar.value !== undefined ? bar.value : bar.seconds) || 0
}

function segments(bar, fallbackColor) {
  fallbackColor = fallbackColor || "#7aa2f7"
  var raw = bar && bar.segments && bar.segments.length
    ? bar.segments : []
  var out = []
  for (var i = 0; i < raw.length; ++i) {
    var item = raw[i] || {}
    var seconds = Number(item.seconds) || 0
    if (!(seconds > 0))
      continue
    var id = String(item.id || "")
    out.push({
      id: id,
      label: cleanLabel(item.label, id),
      color: typeof item.color === "string" && item.color.length > 0
        ? item.color : fallbackColor,
      seconds: seconds,
    })
  }
  if (out.length === 0) {
    var value = barValue(bar)
    if (value > 0) {
      out.push({
        id: "",
        label: "",
        color: fallbackColor,
        seconds: value,
      })
    }
  }
  out.sort(function (a, b) {
    return (b.seconds - a.seconds) || a.id.localeCompare(b.id)
  })
  return out
}

function stack(bar, maxValue, plotHeight, fallbackColor) {
  var value = barValue(bar)
  var parts = segments(bar, fallbackColor)
  var total = 0
  var i
  for (i = 0; i < parts.length; ++i)
    total += parts[i].seconds
  if (!(value > 0) || !(total > 0)) {
    return { value: value, height: 0, segments: [] }
  }
  var max = Number(maxValue) || 0
  var height = max > 0 ? Math.max(2, plotHeight * value / max) : 2
  var out = []
  var offsetPx = 0
  var offsetSeconds = 0
  for (i = 0; i < parts.length; ++i) {
    var part = parts[i]
    var h = height * part.seconds / total
    out.push({
      id: part.id,
      label: part.label,
      color: part.color,
      seconds: part.seconds,
      startFrac: offsetSeconds / total,
      endFrac: (offsetSeconds + part.seconds) / total,
      y: plotHeight - offsetPx - h,
      height: h,
    })
    offsetPx += h
    offsetSeconds += part.seconds
  }
  return { value: value, height: height, segments: out }
}

function hit(rects, x, y, barWidth) {
  if (!rects || !(barWidth > 0))
    return -1
  if (x < 0 || x > barWidth)
    return -1
  for (var i = 0; i < rects.length; ++i) {
    var rect = rects[i]
    if (y >= rect.y && y <= rect.y + rect.height)
      return i
  }
  return -1
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = {
    barValue: barValue,
    matchesFilter: matchesFilter,
    segments: segments,
    stack: stack,
    hit: hit,
  }
}
