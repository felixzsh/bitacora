// Horizontal day-by-hour timeline model for Focustime.
// Builds 24 rows (one per local hour) with category slices stacked by time.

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

function hourLabel(hour) {
  var h = Math.max(0, Math.min(23, Number(hour) || 0))
  return (h < 10 ? "0" : "") + h
}

function sliceAt(model, mx, my, width, height, labelWidth, topPad,
    bottomPad) {
  if (!model || !model.rows || model.rows.length === 0)
    return null
  var rows = model.rows
  var rowHeight = (height - topPad - bottomPad) / rows.length
  if (!(rowHeight > 0))
    return null
  if (mx < labelWidth)
    return null
  var barW = Math.max(1, width - labelWidth - 1)
  var x = mx - labelWidth
  if (x < 0 || x > barW)
    return null
  var hour = Math.floor((my - topPad) / rowHeight)
  if (hour < 0 || hour >= rows.length)
    return null
  var row = rows[hour]
  var rel = x / barW
  var slices = row.slices || []
  for (var i = 0; i < slices.length; ++i) {
    var s = slices[i]
    if (rel >= s.startFrac && rel <= s.endFrac) {
      return {
        hour: hour,
        index: i,
        slice: s,
        row: row,
      }
    }
  }
  return null
}

function build(segments, categories, filter, fallbackColor) {
  fallbackColor = fallbackColor || "#7aa2f7"
  var colors = {}
  var labels = {}
  var list = categories || []
  var i
  for (i = 0; i < list.length; ++i) {
    var c = list[i] || {}
    var cid = String(c.id || "")
    if (!cid) continue
    if (typeof c.color === "string" && c.color.length > 0)
      colors[cid] = c.color
    labels[cid] = cleanLabel(c.label, cid)
  }

  var buckets = []
  for (i = 0; i < 24; ++i)
    buckets.push({ seconds: 0, cats: {} })

  var listSegments = segments || []
  var total = 0
  for (i = 0; i < listSegments.length; ++i) {
    var seg = listSegments[i] || {}
    var category = String(seg.category || "")
    if (filter && !matchesFilter(category, filter))
      continue
    var start = Number(seg.start_ms) || 0
    var end = Number(seg.end_ms) || 0
    if (end <= start)
      continue
    var cur = start
    var guard = 0
    while (cur < end && guard < 1000) {
      guard++
      var d = new Date(cur)
      var hour = d.getHours()
      var next = new Date(d.getFullYear(), d.getMonth(), d.getDate(),
        hour + 1, 0, 0, 0).getTime()
      if (!(next > cur))
        next = cur + 3600000
      var step = Math.min(end, next) - cur
      if (step <= 0) break
      if (hour >= 0 && hour < 24) {
        var seconds = step / 1000
        buckets[hour].seconds += seconds
        buckets[hour].cats[category] =
          (buckets[hour].cats[category] || 0) + seconds
        total += seconds
      }
      cur += step
    }
  }

  var maxSeconds = 0
  for (i = 0; i < 24; ++i)
    if (buckets[i].seconds > maxSeconds)
      maxSeconds = buckets[i].seconds

  var rows = []
  for (i = 0; i < 24; ++i) {
    var bucket = buckets[i]
    var ids = Object.keys(bucket.cats).sort(function (a, b) {
      return (bucket.cats[b] - bucket.cats[a])
        || a.localeCompare(b)
    })
    var slices = []
    var acc = 0
    for (var j = 0; j < ids.length; ++j) {
      var id = ids[j]
      var secs = bucket.cats[id]
      if (secs <= 0) continue
      var startFrac = maxSeconds > 0 ? acc / maxSeconds : 0
      acc += secs
      slices.push({
        id: id,
        label: labels[id] || cleanLabel(id),
        color: colors[id] || fallbackColor,
        seconds: secs,
        startFrac: startFrac,
        endFrac: maxSeconds > 0 ? acc / maxSeconds : 0
      })
    }
    rows.push({
      hour: i,
      label: hourLabel(i),
      seconds: bucket.seconds,
      slices: slices
    })
  }

  return {
    rows: rows,
    total: total,
    maxSeconds: maxSeconds,
  }
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = {
    build: build,
    matchesFilter: matchesFilter,
    hourLabel: hourLabel,
    sliceAt: sliceAt,
  }
}
