// Pure category model helpers mirroring ActivityWatch's categorization UI.
// Kept free of QML imports so they can be tested with plain node.

var DEFAULT_SET_ID = "default";

// ActivityWatch's shipped default categories (aw-webui src/util/classes.ts).
var AW_DEFAULT_CATEGORIES = [
  {
    name: ["Work"],
    rule: {
      type: "regex",
      regex: "Google Docs|Google Sheets|libreoffice|ReText|TextEdit|^Pages$|Obsidian",
    },
    data: { color: "#4ADE80", score: 10 },
  },
  {
    name: ["Work", "Programming"],
    rule: {
      type: "regex",
      regex: "GitHub|Stack Overflow|BitBucket|Gitlab|vim|Spyder|^kate$|Ghidra|Scite|iTerm|Visual Studio Code",
    },
  },
  {
    name: ["Work", "Programming", "ActivityWatch"],
    rule: { type: "regex", regex: "ActivityWatch|aw-", ignore_case: true },
  },
  { name: ["Work", "Image"], rule: { type: "regex", regex: "GIMP|Inkscape" } },
  { name: ["Work", "Video"], rule: { type: "regex", regex: "Kdenlive" } },
  { name: ["Work", "Audio"], rule: { type: "regex", regex: "Audacity" } },
  { name: ["Work", "3D"], rule: { type: "regex", regex: "Blender" } },
  { name: ["Media"], rule: { type: "none" }, data: { color: "#F87171" } },
  {
    name: ["Media", "Games"],
    rule: { type: "regex", regex: "Minecraft|RimWorld" },
    data: { color: "#FB923C" },
  },
  {
    name: ["Media", "Video"],
    rule: { type: "regex", regex: "YouTube|Plex|VLC" },
    data: { color: "#F87171" },
  },
  {
    name: ["Media", "Social Media"],
    rule: {
      type: "regex",
      regex: "reddit|Facebook|Twitter|Instagram|devRant|LinkedIn|Hacker News",
      ignore_case: true,
    },
    data: { color: "#FACC15" },
  },
  {
    name: ["Media", "Music"],
    rule: { type: "regex", regex: "Spotify|Deezer|Amazon Music", ignore_case: true },
    data: { color: "#A3E635" },
  },
  { name: ["Comms"], rule: { type: "none" }, data: { color: "#67E8F9" } },
  {
    name: ["Comms", "IM"],
    rule: {
      type: "regex",
      regex: "Messenger|Telegram|Signal|WhatsApp|Rambox|Slack|Riot|Element|Discord|Nheko|NeoChat|Mattermost|^Texts$",
    },
  },
  {
    name: ["Comms", "Email"],
    rule: { type: "regex", regex: "Gmail|Thunderbird|mutt|alpine|Superhuman" },
  },
  { name: ["Uncategorized"], rule: { type: "none" }, data: { color: "#CCC" } },
];

function isObject(v) {
  return v !== null && typeof v === "object" && !Array.isArray(v)
}

function clone(v) {
  if (v === undefined) return undefined
  return JSON.parse(JSON.stringify(v))
}

function deepEqual(a, b) {
  if (a === b) return true
  if (typeof a !== typeof b) return false
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false
    for (var i = 0; i < a.length; ++i)
      if (!deepEqual(a[i], b[i])) return false
    return true
  }
  if (isObject(a) && isObject(b)) {
    var ka = Object.keys(a)
    var kb = Object.keys(b)
    if (ka.length !== kb.length) return false
    for (var j = 0; j < ka.length; ++j) {
      var k = ka[j]
      if (!Object.prototype.hasOwnProperty.call(b, k) || !deepEqual(a[k], b[k]))
        return false
    }
    return true
  }
  return false
}

function nameKey(name) {
  return JSON.stringify(Array.isArray(name) ? name : [])
}

function validName(name) {
  return Array.isArray(name) && name.length > 0 &&
    name.every(function (s) { return typeof s === "string" && s.length > 0 })
}

function hasNamePrefix(name, prefix) {
  if (!Array.isArray(name) || !Array.isArray(prefix) || name.length < prefix.length)
    return false
  for (var i = 0; i < prefix.length; ++i)
    if (name[i] !== prefix[i]) return false
  return true
}

function normalizeSelectKeys(keys) {
  if (!Array.isArray(keys)) return undefined
  var seen = {}
  var out = []
  for (var i = 0; i < keys.length; ++i) {
    var k = keys[i]
    if (typeof k === "string" && k && !seen[k]) {
      seen[k] = true
      out.push(k)
    }
  }
  return out.length > 0 ? out : undefined
}

function normalizeRule(rule) {
  if (!isObject(rule) || rule.type !== "regex") return { type: "none" }
  var out = clone(rule)
  out.type = "regex"
  if (typeof out.regex !== "string") out.regex = ""
  var keys = normalizeSelectKeys(out.select_keys)
  if (keys) out.select_keys = keys
  else delete out.select_keys
  return out
}

function cleanData(data) {
  if (!isObject(data)) return undefined
  var out = clone(data)
  var keys = Object.keys(out)
  for (var i = 0; i < keys.length; ++i)
    if (out[keys[i]] === undefined) delete out[keys[i]]
  return Object.keys(out).length > 0 ? out : undefined
}

function flattenName(name) {
  var out = Array.isArray(name) ? name.slice() : []
  if (out.length > 2) out = [out[0], out.slice(1).join(" / ")]
  return out
}

function cleanCategory(cat) {
  var out = isObject(cat) ? clone(cat) : {}
  delete out.children
  delete out.parent
  delete out.subname
  delete out.name_pretty
  delete out.depth
  delete out.id
  out.name = flattenName(out.name)
  out.rule = normalizeRule(out.rule)
  var data = cleanData(out.data)
  if (data) out.data = data
  else delete out.data
  return out
}

function cleanCategories(list) {
  if (!Array.isArray(list)) return []
  return list.map(cleanCategory)
}

function cleanSet(set) {
  var out = isObject(set) ? clone(set) : {}
  out.id = String(out.id || DEFAULT_SET_ID)
  out.categories = cleanCategories(out.categories || [])
  if (!Array.isArray(out.tombstones) || out.tombstones.length === 0) {
    delete out.tombstones
  } else {
    var seen = {}
    out.tombstones = out.tombstones.filter(function (t) {
      if (typeof t !== "string" || seen[t]) return false
      seen[t] = true
      return true
    }).map(function (t) {
      try {
        var parsed = JSON.parse(t)
        if (Array.isArray(parsed) && parsed.every(function (s) {
          return typeof s === "string"
        })) return nameKey(flattenName(parsed))
      } catch (e) {}
      return t
    })
  }
  return out
}

function mergeSets(orderedSets) {
  var merged = []
  var seen = {}
  var hidden = {}
  var primary = orderedSets[0]
  if (primary && Array.isArray(primary.tombstones)) {
    for (var t = 0; t < primary.tombstones.length; ++t)
      hidden[primary.tombstones[t]] = true
  }
  for (var i = 0; i < orderedSets.length; ++i) {
    var set = orderedSets[i]
    if (!set || !Array.isArray(set.categories)) continue
    for (var j = 0; j < set.categories.length; ++j) {
      var cat = cleanCategory(set.categories[j])
      var k = nameKey(cat.name)
      if (!seen[k] && (i === 0 || !hidden[k])) {
        seen[k] = true
        merged.push(cat)
      }
    }
  }
  return merged
}

function orderedSets(sets, activeIds) {
  var out = []
  for (var i = 0; i < activeIds.length; ++i) {
    for (var j = 0; j < sets.length; ++j) {
      if (sets[j].id === activeIds[i]) {
        out.push(sets[j])
        break
      }
    }
  }
  return out
}

// Ensure every parent path exists; returned list has parents before children.
function createMissingParents(classes) {
  var cleaned = cleanCategories(classes)
  var existing = new Map()
  for (var i = 0; i < cleaned.length; ++i) {
    var k = nameKey(cleaned[i].name)
    if (!existing.has(k)) existing.set(k, cleaned[i])
  }
  var out = []
  var added = {}
  function ensure(name) {
    if (added[nameKey(name)]) return
    if (name.length > 1) ensure(name.slice(0, -1))
    var key = nameKey(name)
    added[key] = true
    var cat = existing.get(key)
    if (!cat) cat = { name: name.slice(), rule: { type: "none" } }
    out.push(cleanCategory(cat))
  }
  for (var j = 0; j < cleaned.length; ++j)
    if (validName(cleaned[j].name)) ensure(cleaned[j].name)
  return out
}

function computeEffective(sets, activeIds) {
  var ordered = orderedSets(sets || [], activeIds || [])
  if (ordered.length === 0 && sets && sets.length > 0) ordered = [sets[0]]
  return createMissingParents(mergeSets(ordered))
}

function buildHierarchy(classes) {
  var flat = createMissingParents(classes || [])
  var nodes = []
  var byKey = new Map()
  for (var i = 0; i < flat.length; ++i) {
    var c = flat[i]
    var node = cleanCategory(c)
    node.id = i
    node.depth = node.name.length - 1
    node.subname = node.name[node.name.length - 1]
    node.name_pretty = node.name.join(">")
    node.parent = node.depth > 0 ? node.name.slice(0, -1) : null
    node.children = []
    node.own_color = ownColor(node)
    node.effective_color = effectiveColor(node, flat)
    node.effective_score = effectiveScore(node, flat)
    nodes.push(node)
    byKey.set(nameKey(node.name), node)
  }
  for (var j = 0; j < nodes.length; ++j) {
    var n = nodes[j]
    if (n.depth > 0) {
      var parent = byKey.get(nameKey(n.parent))
      if (parent) parent.children.push(n)
    }
  }
  return nodes.filter(function (n) { return n.depth === 0 })
}

function visibleRows(roots, expanded) {
  var rows = []
  var open = expanded || {}
  function walk(list) {
    for (var i = 0; i < list.length; ++i) {
      var n = list[i]
      var key = nameKey(n.name)
      var isOpen = !!open[key]
      rows.push({
        id: n.id,
        key: key,
        category: n,
        depth: n.depth,
        hasChildren: n.children.length > 0,
        expanded: isOpen,
      })
      if (isOpen && n.children.length > 0) walk(n.children)
    }
  }
  walk(roots || [])
  return rows
}

function loadState(settings) {
  var s = isObject(settings) ? settings : {}
  var sets
  var activeIds
  if (Array.isArray(s.category_sets) && s.category_sets.length > 0) {
    sets = s.category_sets.map(cleanSet)
    var seenIds = {}
    sets = sets.filter(function (set) {
      if (!set.id || seenIds[set.id]) return false
      seenIds[set.id] = true
      return true
    })
    activeIds = Array.isArray(s.active_set_ids)
      ? s.active_set_ids.filter(function (id) {
        return typeof id === "string" && sets.some(function (set) { return set.id === id })
      })
      : []
    if (activeIds.length === 0) activeIds = [sets[0].id]
  } else {
    var legacy = Array.isArray(s.classes) ? s.classes : AW_DEFAULT_CATEGORIES
    sets = [{ id: DEFAULT_SET_ID, categories: cleanCategories(legacy) }]
    activeIds = [DEFAULT_SET_ID]
  }
  if (sets.length === 0) {
    sets = [{ id: DEFAULT_SET_ID, categories: cleanCategories(AW_DEFAULT_CATEGORIES) }]
    activeIds = [DEFAULT_SET_ID]
  }
  return {
    sets: sets,
    activeIds: activeIds,
    classes: computeEffective(sets, activeIds),
    dirty: false,
  }
}

function withEffective(sets, activeIds) {
  return computeEffective(sets, activeIds)
}

// Split the effective view's edits back into the primary set (aw-webui's syncToPrimarySet).
function syncToPrimary(state) {
  var sets = clone(state.sets || [])
  var activeIds = (state.activeIds || []).slice()
  if (activeIds.length === 0 || sets.length === 0)
    return { sets: sets, activeIds: activeIds, classes: computeEffective(sets, activeIds) }
  var primaryId = activeIds[0]
  var primarySet = null
  for (var i = 0; i < sets.length; ++i)
    if (sets[i].id === primaryId) { primarySet = sets[i]; break }
  if (!primarySet)
    return { sets: sets, activeIds: activeIds, classes: computeEffective(sets, activeIds) }
  var current = cleanCategories(state.classes || [])
  if (activeIds.length === 1) {
    primarySet.categories = current
    return { sets: sets, activeIds: activeIds, classes: computeEffective(sets, activeIds) }
  }
  var primaryBaseline = primarySet.categories || []
  var primaryNames = {}
  for (var p = 0; p < primaryBaseline.length; ++p)
    primaryNames[nameKey(primaryBaseline[p].name)] = true
  var secondary = new Map()
  for (var a = 1; a < activeIds.length; ++a) {
    var set = null
    for (var s = 0; s < sets.length; ++s)
      if (sets[s].id === activeIds[a]) { set = sets[s]; break }
    if (!set) continue
    for (var c = 0; c < (set.categories || []).length; ++c) {
      var cat = cleanCategory(set.categories[c])
      var key = nameKey(cat.name)
      if (!secondary.has(key)) secondary.set(key, cat)
    }
  }
  var merged = mergeSets(orderedSets(sets, activeIds))
  var mergedNames = {}
  for (var m = 0; m < merged.length; ++m) mergedNames[nameKey(merged[m].name)] = true
  var currentNames = {}
  for (var n = 0; n < current.length; ++n) currentNames[nameKey(current[n].name)] = true
  var tombstones = {}
  if (Array.isArray(primarySet.tombstones))
    for (var t = 0; t < primarySet.tombstones.length; ++t)
      tombstones[primarySet.tombstones[t]] = true
  secondary.forEach(function (cat, key) {
    if (mergedNames[key] && !currentNames[key]) tombstones[key] = true
  })
  for (var cn in currentNames) tombstones[cn] = false
  var tombList = Object.keys(tombstones).filter(function (k) { return tombstones[k] })
  if (tombList.length > 0) primarySet.tombstones = tombList
  else delete primarySet.tombstones

  var synthesized = new Map()
  var withParents = createMissingParents(merged)
  for (var wp = 0; wp < withParents.length; ++wp) {
    var parentCat = withParents[wp]
    var pkey = nameKey(parentCat.name)
    if (!mergedNames[pkey]) synthesized.set(pkey, cleanCategory(parentCat))
  }
  primarySet.categories = current.filter(function (cat) {
    var k = nameKey(cat.name)
    if (primaryNames[k]) return true
    var inherited = secondary.get(k) || synthesized.get(k)
    return !(inherited && deepEqual(cleanCategory(inherited), cleanCategory(cat)))
  })
  return { sets: sets, activeIds: activeIds, classes: computeEffective(sets, activeIds) }
}

function savePayload(state) {
  var synced = syncToPrimary(state)
  var sets = synced.sets.map(cleanSet)
  var activeIds = synced.activeIds.slice()
  return {
    category_sets: sets,
    active_set_ids: activeIds,
    classes: cleanCategories(computeEffective(sets, activeIds)),
  }
}

function isEmptyCategoryParent(c) {
  if (!c || !c.rule || c.rule.type !== "none") return false
  if (!isObject(c.data)) return true
  var keys = Object.keys(c.data)
  for (var i = 0; i < keys.length; ++i)
    if (c.data[keys[i]] !== null && c.data[keys[i]] !== undefined) return false
  return true
}

function parseCategoryScore(value) {
  if (typeof value === "number") return isFinite(value) ? value : undefined
  if (typeof value !== "string" || value.trim() === "") return undefined
  var trimmed = value.trim()
  if (/^[+-]?[1-9]\d{0,2},\d{3}(?:[eE][+-]?\d+)?$/.test(trimmed)) return undefined
  var normalized = trimmed.indexOf(".") === -1 && trimmed.split(",").length === 2
    ? trimmed.replace(",", ".") : trimmed
  var number = Number(normalized)
  return isFinite(number) ? number : undefined
}

function parsePriority(value) {
  if (value === null || value === undefined) return null
  if (typeof value === "string" && value.trim() === "") return null
  var number = Number(value)
  return Number.isInteger(number) && number >= 0 ? number : undefined
}

function validateRegex(re) {
  if (typeof re !== "string" || re === "") return false
  try {
    new RegExp(re)
  } catch (e) {
    return false
  }
  return true
}

function isRegexBroad(re) {
  if (!validateRegex(re)) return false
  if (re.length < 3) return true
  try {
    return new RegExp(re).test(
      "THIS STRING SHOULD PROBABLY NOT MATCH: " +
      "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789")
  } catch (e) {
    return false
  }
}

function validColor(value) {
  return typeof value === "string" &&
    /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(value)
}

function categoryFromKey(classes, name) {
  var key = nameKey(name)
  for (var i = 0; i < (classes || []).length; ++i)
    if (nameKey(classes[i].name) === key) return classes[i]
  return null
}

function ownColor(cat) {
  if (cat && isObject(cat.data) && typeof cat.data.color === "string" &&
      cat.data.color.length > 0)
    return cat.data.color
  return null
}

function effectiveColor(cat, classes) {
  if (!cat || !Array.isArray(cat.name)) return null
  for (var len = cat.name.length; len >= 1; --len) {
    var found = categoryFromKey(classes, cat.name.slice(0, len))
    if (found) {
      var color = ownColor(found)
      if (color) return color
    }
  }
  return null
}

function effectiveScore(cat, classes) {
  if (!cat || !Array.isArray(cat.name)) return 0
  for (var len = cat.name.length; len >= 1; --len) {
    var found = categoryFromKey(classes, cat.name.slice(0, len))
    if (found && isObject(found.data) && found.data.score !== undefined &&
        found.data.score !== null) {
      var parsed = parseCategoryScore(found.data.score)
      if (parsed !== undefined) return parsed
    }
  }
  return 0
}

function findCollision(classes, oldName, form) {
  var parent = Array.isArray(form.parent) ? form.parent.filter(function (s) {
    return typeof s === "string" && s !== ""
  }) : []
  var leaf = typeof form.name === "string" ? form.name.trim() : ""
  if (!leaf) return "nameEmpty"
  var path = parent.concat([leaf])
  if (path.length > 2) return "tooDeep"
  var moving = []
  if (oldName) {
    for (var i = 0; i < classes.length; ++i)
      if (hasNamePrefix(classes[i].name, oldName)) moving.push(classes[i])
  }
  var destinations = [path]
  if (oldName) {
    var own = cleanCategory(categoryFromKey(classes, oldName))
    var ownName = own ? own.name : oldName
    for (var m = 0; m < moving.length; ++m) {
      if (nameKey(moving[m].name) === nameKey(ownName)) continue
      destinations.push(path.concat(moving[m].name.slice(ownName.length)))
    }
  }
  var blocking = classes.filter(function (c) {
    if (oldName && hasNamePrefix(c.name, oldName)) return false
    return !isEmptyCategoryParent(c)
  })
  for (var d = 0; d < destinations.length; ++d) {
    if (destinations[d].length > 2) return "tooDeep"
    for (var b = 0; b < blocking.length; ++b) {
      if (nameKey(destinations[d]) === nameKey(blocking[b].name)) {
        return d === 0 ? "nameTaken" : "descendantTaken:" +
          destinations[d].join(" > ")
      }
    }
  }
  return ""
}

function normalizeFormFields(fields) {
  var out = []
  if (!Array.isArray(fields)) return out
  if (fields.indexOf("app") !== -1) out.push("app")
  if (fields.indexOf("title") !== -1) out.push("title")
  return out
}

function validateEdit(classes, oldName, form) {
  var collision = findCollision(classes, oldName, form)
  if (collision) return collision
  var parent = Array.isArray(form.parent) ? form.parent.filter(function (s) {
    return typeof s === "string" && s !== ""
  }) : []
  var name = parent.concat([String(form.name || "").trim()])
  var isParent = name.length === 1
  var isUncategorized = isParent && name[0].toLowerCase() === "uncategorized"
  if (isParent) {
    if (!validColor(form.color)) return "invalidColor"
    if (!isUncategorized && parseCategoryScore(form.score) === undefined)
      return "invalidParentScore"
    return ""
  }
  if (!validateRegex(form.regex || "")) return "invalidRegex"
  if (normalizeFormFields(form.matchFields).length === 0) return "invalidMatchFields"
  if (parsePriority(form.priority) === undefined) return "invalidPriority"
  if (form.inheritScore !== true && parseCategoryScore(form.score) === undefined)
    return "invalidScore"
  if (form.inheritColor !== true && !validColor(form.color))
    return "invalidColor"
  return ""
}

function applyEdit(state, oldName, form) {
  var error = validateEdit(state.classes || [], oldName, form)
  if (error) return { ok: false, error: error }
  var classes = cleanCategories(state.classes || [])
  var parent = (form.parent || []).filter(function (s) {
    return typeof s === "string" && s !== ""
  })
  var newName = parent.concat([String(form.name).trim()])
  var newKey = nameKey(newName)
  var oldKey = oldName ? nameKey(oldName) : ""
  var target = oldName ? categoryFromKey(classes, oldName) : null
  if (oldName && !target) return { ok: false, error: "notFound" }

  // Drop rule-less placeholder parents occupying destination paths.
  var movingKeys = {}
  if (oldName) {
    for (var i = 0; i < classes.length; ++i) {
      if (hasNamePrefix(classes[i].name, oldName)) {
        var tail = classes[i].name.slice(oldName.length)
        movingKeys[nameKey(newName.concat(tail))] = true
      }
    }
  } else {
    movingKeys[newKey] = true
  }
  classes = classes.filter(function (c) {
    var moving = oldName ? hasNamePrefix(c.name, oldName) : false
    return moving || !(isEmptyCategoryParent(c) && movingKeys[nameKey(c.name)])
  })

  var rule
  var isParent = newName.length === 1
  if (!isParent) {
    rule = isObject(form.ruleExtra) ? clone(form.ruleExtra) : {}
    rule.type = "regex"
    rule.regex = String(form.regex || "")
    if (form.ignoreCase === true) rule.ignore_case = true
    else delete rule.ignore_case
    delete rule.select_keys
    var fields = normalizeFormFields(form.matchFields)
    if (fields.length < 2) rule.select_keys = fields
    var priority = parsePriority(form.priority)
    delete rule.weight
    if (priority !== null) rule.priority = priority
    else delete rule.priority
  } else {
    rule = { type: "none" }
  }

  var existingData = target && isObject(target.data) ? clone(target.data) : {}
  var data = isObject(form.dataExtra) ? clone(form.dataExtra) : existingData
  if (isParent) {
    data.color = form.color
    var sc = parseCategoryScore(form.score)
    if (sc !== undefined) data.score = sc
    else delete data.score
    delete data.ignore
  } else {
    if (form.inheritColor === true) delete data.color
    else data.color = form.color
    if (form.inheritScore === true) delete data.score
    else data.score = parseCategoryScore(form.score)
    if (form.ignore === true) data.ignore = true
    else delete data.ignore
  }
  var dataClean = cleanData(data)

  if (target) {
    for (var j = 0; j < classes.length; ++j) {
      if (!hasNamePrefix(classes[j].name, oldName)) continue
      var suffix = classes[j].name.slice(oldName.length)
      classes[j].name = newName.concat(suffix)
      if (suffix.length === 0) {
        classes[j].rule = normalizeRule(rule)
        if (dataClean) classes[j].data = dataClean
        else delete classes[j].data
      }
    }
  } else {
    var added = { name: newName, rule: normalizeRule(rule) }
    if (dataClean) added.data = dataClean
    classes.push(added)
  }
  classes = createMissingParents(classes)
  return {
    ok: true,
    state: {
      sets: state.sets,
      activeIds: state.activeIds,
      classes: classes,
      dirty: true,
    },
  }
}

function addCategory(state, parentName, baseName) {
  var parent = Array.isArray(parentName) ? parentName.slice() : []
  if (parent.length > 1) return { ok: false, error: "tooDeep" }
  baseName = typeof baseName === "string" && baseName ? baseName : "New category"
  var classes = cleanCategories(state.classes || [])
  var existing = {}
  for (var i = 0; i < classes.length; ++i)
    existing[nameKey(classes[i].name)] = true
  var leaf = baseName
  var counter = 2
  while (existing[nameKey(parent.concat([leaf]))]) {
    leaf = baseName + " (" + counter + ")"
    counter++
  }
  var name = parent.concat([leaf])
  classes.push({
    name: name,
    rule: name.length === 1 ? { type: "none" } : { type: "regex", regex: "" },
  })
  classes = createMissingParents(classes)
  return {
    key: nameKey(name),
    name: name,
    state: {
      sets: state.sets,
      activeIds: state.activeIds,
      classes: classes,
      dirty: true,
    },
  }
}

function removeCategory(state, name) {
  var classes = cleanCategories(state.classes || []).filter(function (c) {
    return !hasNamePrefix(c.name, name)
  })
  return {
    sets: state.sets,
    activeIds: state.activeIds,
    classes: createMissingParents(classes),
    dirty: true,
  }
}

function switchSet(state, id) {
  var exists = (state.sets || []).some(function (s) { return s.id === id })
  if (!exists || (state.activeIds.length === 1 && state.activeIds[0] === id))
    return state
  var synced = syncToPrimary(state)
  synced.activeIds = [id]
  synced.classes = computeEffective(synced.sets, synced.activeIds)
  synced.dirty = true
  return synced
}

function toggleExtraSet(state, id, enabled) {
  if (!id || (state.activeIds && state.activeIds[0] === id)) return state
  var exists = (state.sets || []).some(function (s) { return s.id === id })
  if (!exists) return state
  var synced = syncToPrimary(state)
  var ids = synced.activeIds.slice()
  var has = ids.indexOf(id) !== -1
  if (enabled && !has) ids.push(id)
  else if (!enabled && has) ids = ids.filter(function (x) { return x !== id })
  synced.activeIds = ids
  synced.classes = computeEffective(synced.sets, ids)
  synced.dirty = true
  return synced
}

function createSet(state, id) {
  id = String(id || "").trim()
  if (!id) return { ok: false, error: "setNameEmpty" }
  if ((state.sets || []).some(function (s) { return s.id === id }))
    return { ok: false, error: "setExists" }
  var synced = syncToPrimary(state)
  synced.sets.push({ id: id, categories: [] })
  synced.activeIds = [id]
  synced.classes = computeEffective(synced.sets, synced.activeIds)
  synced.dirty = true
  return { ok: true, state: synced }
}

function renameSet(state, oldId, newId) {
  newId = String(newId || "").trim()
  if (!newId) return { ok: false, error: "setNameEmpty" }
  if (oldId === newId) return { ok: true, state: state }
  if ((state.sets || []).some(function (s) { return s.id === newId }))
    return { ok: false, error: "setExists" }
  var sets = clone(state.sets || [])
  var found = false
  for (var i = 0; i < sets.length; ++i)
    if (sets[i].id === oldId) { sets[i].id = newId; found = true; break }
  if (!found) return { ok: false, error: "notFound" }
  var activeIds = state.activeIds.map(function (id) { return id === oldId ? newId : id })
  return {
    ok: true,
    state: {
      sets: sets,
      activeIds: activeIds,
      classes: computeEffective(sets, activeIds),
      dirty: true,
    },
  }
}

function deleteSet(state, id) {
  if ((state.sets || []).length <= 1) return { ok: false, error: "lastSet" }
  var synced = syncToPrimary(state)
  var sets = synced.sets.filter(function (s) { return s.id !== id })
  if (sets.length === synced.sets.length) return { ok: false, error: "notFound" }
  var activeIds = synced.activeIds.filter(function (x) { return x !== id })
  if (activeIds.length === 0) activeIds = [sets[0].id]
  return {
    ok: true,
    state: {
      sets: sets,
      activeIds: activeIds,
      classes: computeEffective(sets, activeIds),
      dirty: true,
    },
  }
}

function restoreDefaults(state) {
  var synced = syncToPrimary(state)
  var sets = clone(synced.sets)
  var primaryId = synced.activeIds[0] || (sets[0] && sets[0].id)
  var primary = null
  for (var i = 0; i < sets.length; ++i)
    if (sets[i].id === primaryId) { primary = sets[i]; break }
  if (!primary) return state
  primary.categories = cleanCategories(AW_DEFAULT_CATEGORIES)
  delete primary.tombstones
  return {
    sets: sets,
    activeIds: synced.activeIds,
    classes: computeEffective(sets, synced.activeIds),
    dirty: true,
  }
}

function isValidImportCategory(c) {
  if (!isObject(c) || !validName(c.name) || !isObject(c.rule)) return false
  var rule = c.rule
  if (rule.type !== "none" && rule.type !== "regex" && rule.type !== null) return false
  if (rule.type === "regex" && typeof rule.regex !== "string") return false
  if (rule.ignore_case !== undefined && typeof rule.ignore_case !== "boolean")
    return false
  if (rule.priority !== undefined && rule.priority !== null &&
      (typeof rule.priority !== "number" || !isFinite(rule.priority))) return false
  if (rule.weight !== undefined && rule.weight !== null &&
      (typeof rule.weight !== "number" || !isFinite(rule.weight))) return false
  if (rule.select_keys !== undefined && rule.select_keys !== null &&
      (!Array.isArray(rule.select_keys) ||
        !rule.select_keys.every(function (k) { return typeof k === "string" })))
    return false
  if (c.data !== undefined) {
    if (!isObject(c.data)) return false
    if (c.data.color !== undefined && c.data.color !== null &&
        typeof c.data.color !== "string") return false
    if (c.data.score !== undefined && c.data.score !== null &&
        parseCategoryScore(c.data.score) === undefined) return false
  }
  return true
}

function parseImportText(text) {
  var parsed
  try {
    parsed = JSON.parse(text)
  } catch (e) {
    return { ok: false, error: "invalidJson" }
  }
  if (!isObject(parsed) || !Array.isArray(parsed.categories))
    return { ok: false, error: "invalidFormat" }
  for (var i = 0; i < parsed.categories.length; ++i)
    if (!isValidImportCategory(parsed.categories[i]))
      return { ok: false, error: "invalidCategory" }
  return {
    ok: true,
    id: typeof parsed.id === "string" && parsed.id ? parsed.id : undefined,
    categories: parsed.categories.map(function (c) {
      var cat = clone(c)
      if (isObject(cat.data) && typeof cat.data.score === "string")
        cat.data.score = parseCategoryScore(cat.data.score)
      return cleanCategory(cat)
    }),
  }
}

function importReplace(state, parsed) {
  var synced = syncToPrimary(state)
  var sets = clone(synced.sets)
  var categories = cleanCategories(parsed.categories || [])
  if (parsed.id) {
    var existing = null
    for (var i = 0; i < sets.length; ++i)
      if (sets[i].id === parsed.id) { existing = sets[i]; break }
    if (existing) {
      existing.categories = categories
      delete existing.tombstones
    } else {
      sets.push({ id: parsed.id, categories: categories })
    }
    var activeIds = [parsed.id]
    return {
      sets: sets,
      activeIds: activeIds,
      classes: computeEffective(sets, activeIds),
      dirty: true,
    }
  }
  var primaryId = synced.activeIds[0] || (sets[0] && sets[0].id)
  var primary = null
  for (var j = 0; j < sets.length; ++j)
    if (sets[j].id === primaryId) { primary = sets[j]; break }
  if (primary) {
    primary.categories = categories
    delete primary.tombstones
  }
  return {
    sets: sets,
    activeIds: synced.activeIds.slice(),
    classes: computeEffective(sets, synced.activeIds),
    dirty: true,
  }
}

function importAddOnTop(state, parsed) {
  if (!parsed.id) return { ok: false, error: "setIdRequired" }
  var synced = syncToPrimary(state)
  var sets = clone(synced.sets)
  var activeIds = synced.activeIds.slice()
  var id = parsed.id
  var exists = sets.some(function (s) { return s.id === id })
  while (sets.some(function (s) { return s.id === id })) id += "-imported"
  sets.push({ id: id, categories: cleanCategories(parsed.categories || []) })
  if (activeIds.indexOf(id) === -1) activeIds.push(id)
  return {
    ok: true,
    state: {
      sets: sets,
      activeIds: activeIds,
      classes: computeEffective(sets, activeIds),
      dirty: true,
    },
  }
}

function exportObject(state) {
  return {
    id: (state.activeIds && state.activeIds[0]) || DEFAULT_SET_ID,
    categories: cleanCategories(state.classes || []),
  }
}

function exportJson(state, pretty) {
  return JSON.stringify(exportObject(state), null, pretty ? 2 : 0)
}

function formFromCategory(cat, classes) {
  var rule = normalizeRule(cat && cat.rule)
  var name = cat && Array.isArray(cat.name) ? flattenName(cat.name) : []
  var isParent = name.length <= 1
  var parent = name.length > 1 ? name.slice(0, -1) : []
  var storedKeys = rule.type === "regex" ? normalizeSelectKeys(rule.select_keys) : undefined
  var extra = {}
  if (!isParent && rule.type === "regex") {
    var known = {
      type: true, regex: true, ignore_case: true, priority: true, weight: true,
      select_keys: true,
    }
    for (var k in rule) if (Object.prototype.hasOwnProperty.call(rule, k) && !known[k])
      extra[k] = clone(rule[k])
  }
  var dataExtra = {}
  if (cat && isObject(cat.data)) {
    for (var dk in cat.data) {
      if (Object.prototype.hasOwnProperty.call(cat.data, dk) &&
          dk !== "color" && dk !== "score" && dk !== "ignore")
        dataExtra[dk] = clone(cat.data[dk])
    }
  }
  var storedScore = cat && isObject(cat.data) ? cat.data.score : undefined
  var parsedScore = parseCategoryScore(storedScore)
  var priorityValue = !isParent && rule.type === "regex"
    ? (rule.priority !== undefined ? rule.priority : rule.weight) : undefined
  var base = {
    oldName: cat && Array.isArray(cat.name) ? name.slice() : null,
    name: name.length > 0 ? name[name.length - 1] : "",
    parent: parent,
    ruleType: isParent ? "none" : "regex",
    regex: !isParent && rule.type === "regex" ? String(rule.regex || "") : "",
    ignoreCase: !isParent && rule.type === "regex" && rule.ignore_case === true,
    matchFields: !isParent && storedKeys
      ? normalizeFormFields(storedKeys) : ["app", "title"],
    priority: typeof priorityValue === "number" && Number.isInteger(priorityValue)
      ? String(priorityValue) : "",
    ruleExtra: extra,
    dataExtra: dataExtra,
    inheritColor: isParent ? false : !ownColor(cat),
    inheritedColor: !isParent && name.length > 1
      ? effectiveColor({ name: name.slice(0, -1) }, classes) : null,
    color: ownColor(cat) || (!isParent ? effectiveColor(cat, classes) : null)
      || "#7aa2f7",
    inheritScore: isParent ? false : (storedScore === null || storedScore === undefined),
    score: parsedScore !== undefined ? String(parsedScore)
      : (storedScore !== undefined && storedScore !== null ? String(storedScore) : ""),
    ignore: !isParent && !!(cat && isObject(cat.data) && cat.data.ignore === true),
  }
  return base
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = {
  DEFAULT_SET_ID: DEFAULT_SET_ID,
  AW_DEFAULT_CATEGORIES: AW_DEFAULT_CATEGORIES,
  clone: clone,
  deepEqual: deepEqual,
  nameKey: nameKey,
  normalizeRule: normalizeRule,
  flattenName: flattenName,
  normalizeSelectKeys: normalizeSelectKeys,
  normalizeFormFields: normalizeFormFields,
  cleanCategory: cleanCategory,
  cleanCategories: cleanCategories,
  cleanSet: cleanSet,
  mergeSets: mergeSets,
  createMissingParents: createMissingParents,
  computeEffective: computeEffective,
  buildHierarchy: buildHierarchy,
  visibleRows: visibleRows,
  loadState: loadState,
  syncToPrimary: syncToPrimary,
  savePayload: savePayload,
  parseCategoryScore: parseCategoryScore,
  parsePriority: parsePriority,
  validateRegex: validateRegex,
  isRegexBroad: isRegexBroad,
  validColor: validColor,
  ownColor: ownColor,
  effectiveColor: effectiveColor,
  effectiveScore: effectiveScore,
  findCollision: findCollision,
  validateEdit: validateEdit,
  applyEdit: applyEdit,
  addCategory: addCategory,
  removeCategory: removeCategory,
  switchSet: switchSet,
  toggleExtraSet: toggleExtraSet,
  createSet: createSet,
  renameSet: renameSet,
  deleteSet: deleteSet,
  restoreDefaults: restoreDefaults,
  isValidImportCategory: isValidImportCategory,
  parseImportText: parseImportText,
  importReplace: importReplace,
  importAddOnTop: importAddOnTop,
  exportObject: exportObject,
  exportJson: exportJson,
  formFromCategory: formFromCategory,
  }
}
