// Plain node tests for js/CategoryStore.js: `node tests/categories.test.js`
const assert = require("node:assert")
const C = require("../js/CategoryStore.js")

function stateFrom(categories, id) {
  return C.loadState({
    category_sets: [{ id: id || "default", categories: categories }],
    active_set_ids: [id || "default"],
  })
}

// loadState migrates legacy `classes` into a default set.
let legacy = C.loadState({
  classes: [{ name: ["Dev"], rule: { type: "regex", regex: "code" }, data: { color: "#fff" } }],
})
assert.deepStrictEqual(legacy.activeIds, ["default"])
assert.strictEqual(legacy.sets.length, 1)
assert.strictEqual(legacy.classes[0].name[0], "Dev")

// Missing settings fall back to AW's shipped defaults.
let fresh = C.loadState({})
assert.ok(fresh.classes.some(c => c.name.join(">") === "Work>Programming"))
assert.ok(fresh.classes.some(c => c.name.join(">") === "Uncategorized"))

// cleanCategory normalizes rules, select_keys and drops UI-only fields.
let cleaned = C.cleanCategory({
  id: 4,
  name: ["P", "A"],
  rule: { type: "regex", regex: "x", select_keys: ["app", "app", "", "title"] },
  parent: [],
  children: [],
})
assert.deepStrictEqual(cleaned.rule, {
  type: "regex", regex: "x", select_keys: ["app", "title"],
})
assert.strictEqual(cleaned.id, undefined)
assert.deepStrictEqual(C.cleanCategory({ name: ["Parent"], rule: { type: "regex", regex: "x" } }).rule, {
  type: "regex", regex: "x",
})
assert.deepStrictEqual(C.cleanCategory({ name: ["N"], rule: { type: null } }).rule, {
  type: "none",
})
assert.deepStrictEqual(C.cleanCategory({ name: ["A", "B", "C"], rule: { type: "none" } }).name,
  ["A", "B / C"])

// Hierarchy inserts missing parents and flattens according to expansion.
let state = stateFrom([
  { name: ["Work", "Code"], rule: { type: "regex", regex: "code" } },
  { name: ["Work"], rule: { type: "none" }, data: { color: "#4ADE80" } },
  { name: ["Media"], rule: { type: "none" } },
])
let roots = C.buildHierarchy(state.classes)
assert.strictEqual(roots.length, 2)
assert.strictEqual(roots[0].name[0], "Work")
assert.strictEqual(roots[0].children[0].name[1], "Code")
assert.strictEqual(C.visibleRows(roots, {}).length, 2)
assert.strictEqual(C.visibleRows(roots, { [C.nameKey(["Work"])]: true }).length, 3)

// Edit adds/renames/reparents a category and its descendants.
let add = C.addCategory(state, ["Work"], "Shell")
assert.strictEqual(add.name.join(">"), "Work>Shell")
state = add.state
let form = C.formFromCategory(
  C.buildHierarchy(state.classes)[0].children.find(c => c.name[1] === "Shell"),
  state.classes,
)
form.name = "Terminal"
form.parent = ["Media"]
form.ruleType = "regex"
form.regex = "alacritty|kitty"
form.ignoreCase = true
form.matchFields = ["app"]
form.priority = "15"
form.inheritColor = false
form.color = "#73daca"
form.inheritScore = false
form.score = "5"
form.ignore = true
let edit = C.applyEdit(state, add.name, form)
assert.strictEqual(edit.ok, true)
assert.ok(edit.state.classes.some(c => c.name.join(">") === "Media>Terminal"))
assert.ok(C.applyEdit(state, add.name, Object.assign({}, form, { name: "Code", parent: ["Work"] }))
  .error === "nameTaken")
// Reparenting children follows the renamed parent.
let treeState = stateFrom([
  { name: ["Old"], rule: { type: "none" } },
  { name: ["Old", "Child"], rule: { type: "regex", regex: "x" } },
])
let f = C.formFromCategory(C.createMissingParents(treeState.classes)[0], treeState.classes)
f.name = "New"
let renamed = C.applyEdit(treeState, ["Old"], {
  name: "New", parent: [], ruleType: "none",
  color: "#7aa2f7", score: "5", inheritColor: false, inheritScore: false,
})
assert.strictEqual(renamed.ok, true)
assert.ok(renamed.state.classes.some(c => c.name.join(">") === "New>Child"))

// Validation rejects bad regex/priority/score and enforces two levels.
assert.strictEqual(C.validateEdit(state.classes, null, {
  name: "X", parent: ["Work"], regex: "(",
  matchFields: ["app", "title"], inheritColor: true, inheritScore: true,
}), "invalidRegex")
assert.strictEqual(C.validateEdit(state.classes, null, {
  name: "X", parent: ["Work"], regex: "abc", priority: "1.5",
  matchFields: ["app", "title"], inheritColor: true, inheritScore: true,
}), "invalidPriority")
assert.strictEqual(C.validateEdit(state.classes, null, {
  name: "X", parent: ["Work"], regex: "abc", priority: "",
  matchFields: [], inheritColor: true, inheritScore: true,
}), "invalidMatchFields")
assert.strictEqual(C.validateEdit(state.classes, null, {
  name: "X", parent: ["Work", "Code"], regex: "abc",
  matchFields: ["app"], inheritColor: true, inheritScore: true,
}), "tooDeep")
assert.strictEqual(C.validateEdit(state.classes, null, {
  name: "ParentX", parent: [], color: "#7aa2f7", score: "",
}), "invalidParentScore")
let newParent = C.applyEdit(state, null, {
  name: "ParentX", parent: [], ruleType: "regex", regex: "ignored",
  color: "#123456", score: "7", inheritColor: true, inheritScore: true,
})
assert.strictEqual(newParent.ok, true)
let parentCat = newParent.state.classes.find(c => c.name.join(">") === "ParentX")
assert.deepStrictEqual(parentCat.rule, { type: "none" })
assert.strictEqual(parentCat.data.score, 7)
assert.strictEqual(parentCat.data.color, "#123456")
assert.strictEqual(C.parseCategoryScore("1,5"), 1.5)
assert.strictEqual(C.parseCategoryScore("1,000"), undefined)

// savePayload syncs single-set edits into category_sets/classes.
let payload = C.savePayload(edit.state)
assert.strictEqual(payload.category_sets[0].categories.some(
  c => c.name.join(">") === "Media>Terminal"), true)
assert.strictEqual(payload.classes.some(c => c.name.join(">") === "Media>Terminal"), true)
assert.strictEqual(payload.classes.find(c => c.name.join(">") === "Media>Terminal")
  .rule.priority, 15)
assert.strictEqual(payload.classes.find(c => c.name.join(">") === "Media>Terminal")
  .data.color, "#73daca")
assert.strictEqual(payload.classes.find(c => c.name.join(">") === "Media>Terminal")
  .data.ignore, true)

// Multi-set merge: first set wins; tombstones hide secondary names.
let multi = C.loadState({
  category_sets: [
    { id: "mine", categories: [{ name: ["A"], rule: { type: "regex", regex: "one" } }] },
    { id: "shared", categories: [
      { name: ["A"], rule: { type: "regex", regex: "old" } },
      { name: ["B"], rule: { type: "regex", regex: "two" } },
    ] },
  ],
  active_set_ids: ["mine", "shared"],
})
assert.strictEqual(multi.classes.find(c => c.name[0] === "A").rule.regex, "one")
assert.ok(multi.classes.some(c => c.name[0] === "B"))
let removedB = C.removeCategory(multi, ["B"])
let saved = C.savePayload(removedB)
assert.ok(saved.category_sets[0].tombstones.includes(C.nameKey(["B"])))
let reloaded = C.loadState(saved)
assert.ok(!reloaded.classes.some(c => c.name[0] === "B"))

// Set management.
let made = C.createSet(state, "second")
assert.strictEqual(made.ok, true)
assert.deepStrictEqual(made.state.activeIds, ["second"])
let combined = C.toggleExtraSet(made.state, "default", true)
assert.deepStrictEqual(combined.activeIds, ["second", "default"])
assert.strictEqual(C.deleteSet(combined, "default").ok, true)
assert.strictEqual(C.deleteSet(C.loadState({}), "default").ok, false)

// Import/export roundtrip in ActivityWatch export format.
let exported = JSON.parse(C.exportJson(edit.state))
assert.strictEqual(exported.id, "default")
assert.ok(Array.isArray(exported.categories))
let parsed = C.parseImportText(JSON.stringify({
  id: "imported",
  categories: [{
    name: ["Dev"],
    rule: { type: "regex", regex: "code", ignore_case: true, select_keys: ["app"] },
    data: { color: "#7aa2f7", score: "4" },
  }],
}))
assert.strictEqual(parsed.ok, true)
let imported = C.importReplace(state, parsed)
assert.deepStrictEqual(imported.activeIds, ["imported"])
assert.strictEqual(imported.classes[0].data.score, 4)
let onTop = C.importAddOnTop(state, parsed)
assert.strictEqual(onTop.ok, true)
assert.deepStrictEqual(onTop.state.activeIds, ["default", "imported"])
assert.strictEqual(C.parseImportText("{").ok, false)
assert.strictEqual(C.parseImportText(JSON.stringify({ categories: [null] })).ok, false)

console.log("categories.test.js: ok")
