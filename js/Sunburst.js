// Two-level sunburst model for Focustime's category chart.
// Input is the flat `categories` list from the Rust report; ids may be
// "Parent>Child" (or a single flat id). Pure JS so it can be node-tested.

function build(categories, fallbackColor) {
  fallbackColor = fallbackColor || "#7aa2f7"
  var list = categories || []
  var groups = []
  var index = {}
  var i
  for (i = 0; i < list.length; ++i) {
    var item = list[i] || {}
    var id = String(item.id || "").trim()
    if (!id) continue
    var secs = Math.max(0, Number(item.seconds) || 0)
    if (secs <= 0) continue
    var gt = id.indexOf(">")
    var parentId = (gt >= 0 ? id.slice(0, gt) : id).trim()
    var childId = gt >= 0 ? id.slice(gt + 1).trim() : ""
    if (!parentId) continue
    var rawLabel = String(item.label || id)
    var lgt = rawLabel.indexOf(">")
    var parentLabel = lgt >= 0
      ? rawLabel.slice(0, lgt).trim() : rawLabel.trim()
    var childLabel = lgt >= 0 ? rawLabel.slice(lgt + 1).trim() : childId
    if (!parentLabel) parentLabel = parentId
    var color = typeof item.color === "string" && item.color.length > 0
      ? item.color : fallbackColor
    var group = index[parentId]
    if (!group) {
      group = {
        kind: "parent",
        id: parentId,
        parentId: parentId,
        label: parentLabel,
        color: color,
        seconds: 0,
        directSeconds: 0,
        children: [],
        startFrac: 0,
        endFrac: 0,
      }
      index[parentId] = group
      groups.push(group)
    }
    group.seconds += secs
    if (childId) {
      if (!childLabel) childLabel = childId
      group.children.push({
        kind: "child",
        id: id,
        parentId: parentId,
        parentLabel: parentLabel,
        childLabel: childLabel,
        label: parentLabel + " › " + childLabel,
        color: color,
        seconds: secs,
        startFrac: 0,
        endFrac: 0,
      })
    } else {
      group.directSeconds += secs
      group.label = parentLabel
      group.color = color
    }
  }
  if (groups.length === 0)
    return { parents: [], arcs: [], total: 0 }

  groups.sort(function (a, b) {
    return (b.seconds - a.seconds) || a.label.localeCompare(b.label)
  })
  var total = 0
  for (i = 0; i < groups.length; ++i) {
    var g = groups[i]
    g.children.sort(function (a, b) {
      return (b.seconds - a.seconds)
        || a.childLabel.localeCompare(b.childLabel)
    })
    if (g.children.length > 0)
      g.color = g.children[0].color
    total += g.seconds
  }
  if (total <= 0)
    return { parents: [], arcs: [], total: 0 }

  var acc = 0
  var arcs = []
  for (i = 0; i < groups.length; ++i) {
    g = groups[i]
    var start = acc / total
    acc += g.seconds
    g.startFrac = start
    g.endFrac = acc / total
    if (g.children.length > 0) {
      var childSum = 0
      var j
      for (j = 0; j < g.children.length; ++j)
        childSum += g.children[j].seconds
      if (childSum > 0) {
        var childAcc = start
        for (j = 0; j < g.children.length; ++j) {
          var c = g.children[j]
          c.startFrac = childAcc
          childAcc += (g.endFrac - g.startFrac)
            * (c.seconds / childSum)
          c.endFrac = childAcc
        }
      }
    }
    arcs.push(g)
    for (var k = 0; k < g.children.length; ++k)
      arcs.push(g.children[k])
  }
  return { parents: groups, arcs: arcs, total: total }
}

function find(model, id) {
  if (!model || !id) return null
  var parents = model.parents || []
  var i
  for (i = 0; i < parents.length; ++i)
    if (parents[i].id === id) return parents[i]
  for (i = 0; i < parents.length; ++i) {
    var children = parents[i].children || []
    for (var j = 0; j < children.length; ++j)
      if (children[j].id === id) return children[j]
  }
  return null
}

function arcAt(model, frac, kind) {
  if (!model || !model.parents || model.parents.length === 0)
    return null
  var f = Number(frac) || 0
  if (f < 0) f += 1
  if (f >= 1) f -= 1
  var i
  var parents = model.parents
  if (kind === "parent") {
    for (i = 0; i < parents.length; ++i) {
      var p = parents[i]
      if (f >= p.startFrac && f < p.endFrac) return p
    }
    return null
  }
  if (kind === "child") {
    for (i = 0; i < parents.length; ++i) {
      var children = parents[i].children || []
      for (var j = 0; j < children.length; ++j) {
        var c = children[j]
        if (f >= c.startFrac && f < c.endFrac) return c
      }
    }
  }
  return null
}

function matchesFilter(id, filter) {
  if (!filter) return false
  var value = String(id || "")
  var target = String(filter)
  return value === target || value.indexOf(target + ">") === 0
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = {
    build: build,
    find: find,
    arcAt: arcAt,
    matchesFilter: matchesFilter,
  }
}
