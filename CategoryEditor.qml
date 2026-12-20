import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "js/CategoryStore.js" as CategoryStore
import "js/Format.js" as Format

// Visual editor for ActivityWatch's real category settings.
// The whole panel switches to this view; top-left arrow returns to it.
Item {
    id: editor
    property var service: null
    property var strings: null
    property real maxBodyHeight: 520

    readonly property color textColor: Commons.Color.popups.text
    readonly property color dimText: Util.alpha(Commons.Color.popups.text, 0.65)
    readonly property color trackColor: Util.alpha(Commons.Color.popups.text, 0.10)
    readonly property color accent: Commons.Color.accent
    readonly property color urgent: Commons.Color.urgent
    readonly property color good: "#9ece6a"
    readonly property color warning: "#e0af68"

    signal closeRequested()

    property var draft: null
    property var roots: []
    property var rows: []
    property var expanded: ({})
    property string view: "list"
    property var form: ({
        oldName: null, name: "", parent: [], ruleType: "none", regex: "",
        ignoreCase: false, matchFields: ["app", "title"], priority: "",
        ruleExtra: {}, dataExtra: {}, inheritColor: true, color: "#7aa2f7",
        inheritScore: true, score: "", ignore: false
    })
    property string editingOldKey: ""
    property var editingOldName: null
    readonly property bool formIsChild: !!editor.form
        && Array.isArray(editor.form.parent) && editor.form.parent.length > 0
    property string formError: ""
    property string message: ""
    property bool messageError: false
    property bool loadedOnce: false
    property bool forceReload: false
    property bool awaitingSave: false
    property bool addingSet: false
    property string newSetName: ""
    property string newSetError: ""
    property bool confirmDeleteSet: false
    property bool confirmDeleteCategory: false
    property bool parentPickerOpen: false
    property string importText: ""
    property string importError: ""
    property var importParsed: null
    property string exportText: ""
    property string lastDialogPath: ""
    property string dialogPurpose: ""
    property string pickOutput: ""
    property string readOutput: ""
    property string clipError: ""
    property string writeError: ""

    readonly property string activeSetId: editor.draft
        && editor.draft.activeIds && editor.draft.activeIds.length > 0
        ? editor.draft.activeIds[0] : ""

    readonly property var otherSets: {
        if (!editor.draft || !editor.draft.sets)
            return []
        var out = []
        for (var i = 0; i < editor.draft.sets.length; ++i) {
            if (editor.draft.sets[i].id !== editor.activeSetId)
                out.push(editor.draft.sets[i])
        }
        return out
    }

    readonly property bool formValid: editor.view === "edit"
        && !!editor.form && editor.formError === ""

    readonly property string titleText: {
        if (editor.view === "edit") {
            if (editor.editingOldKey) {
                return editor.formIsChild
                    ? strings.t("editor.editChildTitle")
                    : strings.t("editor.editParentTitle")
            }
            return editor.formIsChild
                ? strings.t("editor.newChildTitle")
                : strings.t("editor.newParentTitle")
        }
        if (editor.view === "import")
            return strings.t("editor.importTitle")
        if (editor.view === "export")
            return strings.t("editor.exportTitle")
        return strings.t("editor.title")
    }

    readonly property string bannerText: {
        if (editor.messageError && editor.message)
            return editor.message
        if (editor.service && editor.service.categoriesError
                && editor.draft && !editor.service.categoriesLoading
                && !editor.service.categoriesSaving)
            return strings.t("editor.saveError") + ": "
                + Format.safeText(editor.service.categoriesError, 220)
        return editor.message || ""
    }
    readonly property bool bannerIsError: editor.messageError
        || (!!editor.service && editor.service.categoriesError.length > 0
            && !!editor.draft && !editor.service.categoriesLoading
            && !editor.service.categoriesSaving)

    readonly property var parentOptions: {
        var list = [{
            name: [],
            label: strings ? strings.t("editor.noneParent") : "None"
        }]
        if (!editor.draft)
            return list
        var exclude = editor.editingOldName
        var seen = {}
        var flat = CategoryStore.createMissingParents(editor.draft.classes || [])
        for (var i = 0; i < flat.length; ++i) {
            var name = flat[i].name
            if (!Array.isArray(name) || name.length !== 1)
                continue
            if (exclude && exclude.length > 0 && editor.isPrefix(name, exclude))
                continue
            var key = CategoryStore.nameKey(name)
            if (seen[key])
                continue
            seen[key] = true
            list.push({ name: name.slice(), label: name.join(" > ") })
        }
        return list
    }

    readonly property var palette: [
        "#7aa2f7", "#7dcfff", "#9ece6a", "#bb9af7",
        "#f7768e", "#ff9e64", "#e0af68", "#73daca",
        "#2ac3de", "#b4f9f8", "#9d7cd8", "#565f89",
        "#8a8a8a", "#f87171", "#facc15", "#a3e635"
    ]

    function isPrefix(name, prefix) {
        if (!Array.isArray(name) || !Array.isArray(prefix)
                || name.length < prefix.length)
            return false
        for (var i = 0; i < prefix.length; ++i)
            if (name[i] !== prefix[i])
                return false
        return true
    }

    function scrollTop() {
        bodyFlick.contentY = 0
    }

    function refreshTree() {
        if (!editor.draft) {
            editor.roots = []
            editor.rows = []
            return
        }
        var roots = CategoryStore.buildHierarchy(editor.draft.classes || [])
        editor.roots = roots
        editor.rows = CategoryStore.visibleRows(roots, editor.expanded)
    }

    function resetExpanded() {
        var next = {}
        if (editor.draft) {
            var flat = CategoryStore.createMissingParents(editor.draft.classes || [])
            for (var i = 0; i < flat.length; ++i)
                if (flat[i].name && flat[i].name.length === 1)
                    next[CategoryStore.nameKey(flat[i].name)] = true
        }
        editor.expanded = next
    }

    function toggleExpanded(row) {
        if (!row || !row.hasChildren)
            return
        var next = {}
        for (var k in editor.expanded)
            next[k] = editor.expanded[k]
        next[row.key] = !next[row.key]
        editor.expanded = next
        editor.refreshTree()
    }

    function loadFromSettings(settings) {
        if (!settings)
            return
        editor.draft = CategoryStore.loadState(settings)
        editor.loadedOnce = true
        editor.view = "list"
        editor.form = editor.blankForm()
        editor.editingOldKey = ""
        editor.editingOldName = null
        editor.formError = ""
        editor.parentPickerOpen = false
        editor.confirmDeleteCategory = false
        editor.confirmDeleteSet = false
        editor.addingSet = false
        editor.newSetError = ""
        editor.resetExpanded()
        editor.refreshTree()
    }

    function activate() {
        editor.confirmDeleteSet = false
        editor.confirmDeleteCategory = false
        editor.addingSet = false
        editor.parentPickerOpen = false
        editor.message = ""
        editor.messageError = false
        if (!editor.service) {
            if (!editor.draft) {
                editor.draft = CategoryStore.loadState({})
                editor.resetExpanded()
                editor.refreshTree()
            }
            return
        }
        if (!editor.draft || !editor.draft.dirty || !editor.loadedOnce) {
            if (!editor.service.categoriesLoading
                    && !editor.service.categoriesSaving)
                editor.service.loadAwSettings()
            else if (editor.service.awSettings)
                editor.loadFromSettings(editor.service.awSettings)
        }
    }

    function reloadFromServer() {
        if (!editor.service) {
            editor.draft = CategoryStore.loadState({})
            editor.resetExpanded()
            editor.refreshTree()
            return
        }
        editor.forceReload = true
        if (!editor.service.categoriesLoading
                && !editor.service.categoriesSaving)
            editor.service.loadAwSettings()
    }

    function discardDraft() {
        editor.message = ""
        editor.messageError = false
        editor.reloadFromServer()
    }

    function saveDraft() {
        if (!editor.draft || !editor.draft.dirty || !editor.service)
            return
        if (editor.service.categoriesLoading || editor.service.categoriesSaving)
            return
        editor.message = ""
        editor.messageError = false
        editor.awaitingSave = true
        var payload = CategoryStore.savePayload(editor.draft)
        editor.service.saveAwSettings(payload)
    }

    function goBack() {
        if (editor.view === "list") {
            editor.closeRequested()
            return
        }
        editor.view = "list"
        editor.form = editor.blankForm()
        editor.editingOldKey = ""
        editor.editingOldName = null
        editor.formError = ""
        editor.parentPickerOpen = false
        editor.confirmDeleteCategory = false
        editor.importParsed = null
        editor.importError = ""
        editor.message = ""
        editor.messageError = false
        editor.scrollTop()
        editor.refreshTree()
    }

    function blankForm() {
        return {
            oldName: null, name: "", parent: [], ruleType: "none", regex: "",
            ignoreCase: false, matchFields: ["app", "title"], priority: "",
            ruleExtra: {}, dataExtra: {}, inheritColor: true, color: "#7aa2f7",
            inheritScore: true, score: "", ignore: false
        }
    }

    function focusNameField() {
        if (editor.view === "edit" && nameField) {
            nameField.inputItem.forceActiveFocus()
            nameField.inputItem.selectAll()
        }
    }

    function focusNewSetField() {
        if (editor.addingSet && newSetField)
            newSetField.inputItem.forceActiveFocus()
    }

    function focusImportArea() {
        if (editor.view === "import" && importArea)
            importArea.forceActiveFocus()
    }

    function parentLabel() {
        if (!editor.form || !editor.form.parent
                || editor.form.parent.length === 0)
            return strings.t("editor.noneParent")
        return editor.form.parent.join(" > ")
    }

    function setForm(key, value) {
        if (!editor.form)
            return
        var next = {}
        for (var k in editor.form)
            next[k] = editor.form[k]
        next[key] = value
        editor.form = next
        editor.revalidateForm()
    }

    function revalidateForm() {
        if (editor.view !== "edit" || !editor.form || !editor.draft) {
            editor.formError = ""
            return
        }
        editor.formError = CategoryStore.validateEdit(
            editor.draft.classes || [], editor.editingOldName, editor.form)
    }

    function formErrorText(code) {
        if (!code)
            return ""
        if (code.indexOf("descendantTaken:") === 0)
            return strings.t("editor.errDescendantTaken")
                .arg(code.slice("descendantTaken:".length))
        if (code === "nameEmpty") return strings.t("editor.errNameEmpty")
        if (code === "nameTaken") return strings.t("editor.errNameTaken")
        if (code === "invalidRegex") return strings.t("editor.errRegex")
        if (code === "invalidPriority") return strings.t("editor.errPriority")
        if (code === "invalidScore") return strings.t("editor.errScore")
        if (code === "invalidColor") return strings.t("editor.errColor")
        if (code === "invalidMatchFields") return strings.t("editor.errMatchFields")
        if (code === "notFound") return strings.t("editor.errNotFound")
        if (code === "tooDeep") return strings.t("editor.errTooDeep")
        if (code === "invalidParentScore") return strings.t("editor.errParentScore")
        return strings.t("editor.errGeneric")
    }

    function uniqueCategoryName(parentName) {
        var used = {}
        var classes = editor.draft ? editor.draft.classes || [] : []
        for (var i = 0; i < classes.length; ++i)
            used[CategoryStore.nameKey(classes[i].name)] = true
        var base = strings ? strings.t("editor.newTitle") : "New category"
        var leaf = base
        var counter = 2
        while (used[CategoryStore.nameKey(parentName.concat([leaf]))]) {
            leaf = base + " (" + counter + ")"
            counter++
        }
        return leaf
    }

    function openNew(parentName) {
        var parent = Array.isArray(parentName) ? parentName.slice() : []
        var isChild = parent.length > 0
        editor.editingOldKey = ""
        editor.editingOldName = null
        editor.form = Object.assign(editor.blankForm(), {
            name: editor.uniqueCategoryName(parent),
            parent: parent,
            ruleType: isChild ? "regex" : "none",
            inheritColor: !isChild,
            inheritScore: !isChild,
            score: ""
        })
        editor.formError = ""
        editor.confirmDeleteCategory = false
        editor.parentPickerOpen = false
        editor.message = ""
        editor.messageError = false
        editor.view = "edit"
        editor.revalidateForm()
        editor.scrollTop()
        Qt.callLater(editor.focusNameField)
    }

    function openEdit(row) {
        if (!row || !row.category || !editor.draft)
            return
        editor.editingOldKey = row.key
        editor.editingOldName = row.category.name.slice()
        editor.form = CategoryStore.formFromCategory(row.category,
            editor.draft.classes)
        editor.formError = ""
        editor.confirmDeleteCategory = false
        editor.parentPickerOpen = false
        editor.message = ""
        editor.messageError = false
        editor.view = "edit"
        editor.revalidateForm()
        editor.scrollTop()
        Qt.callLater(editor.focusNameField)
    }

    function applyForm() {
        if (!editor.form || !editor.draft || editor.formError !== "")
            return
        var result = CategoryStore.applyEdit(editor.draft,
            editor.editingOldName, editor.form)
        if (!result.ok) {
            editor.formError = result.error
            return
        }
        editor.draft = Object.assign({}, result.state, { dirty: true })
        editor.view = "list"
        editor.form = editor.blankForm()
        editor.editingOldKey = ""
        editor.editingOldName = null
        editor.formError = ""
        editor.confirmDeleteCategory = false
        editor.parentPickerOpen = false
        editor.message = ""
        editor.messageError = false
        editor.refreshTree()
        editor.scrollTop()
    }

    function deleteEditingCategory() {
        if (!editor.editingOldName || !editor.draft)
            return
        if (!editor.confirmDeleteCategory) {
            editor.confirmDeleteCategory = true
            return
        }
        editor.draft = CategoryStore.removeCategory(editor.draft,
            editor.editingOldName)
        editor.draft = Object.assign({}, editor.draft, { dirty: true })
        editor.view = "list"
        editor.form = editor.blankForm()
        editor.editingOldKey = ""
        editor.editingOldName = null
        editor.confirmDeleteCategory = false
        editor.formError = ""
        editor.message = ""
        editor.messageError = false
        editor.refreshTree()
        editor.scrollTop()
    }

    function toggleMatchField(field) {
        if (!editor.form)
            return
        var fields = (editor.form.matchFields || []).slice()
        var idx = fields.indexOf(field)
        if (idx === -1)
            fields.push(field)
        else
            fields.splice(idx, 1)
        editor.setForm("matchFields", fields)
    }

    function ruleSummary(cat) {
        if (!cat || !cat.rule)
            return strings.t("editor.noRule")
        var rule = cat.rule
        if (rule.type !== "regex") {
            return cat.name && cat.name.length === 1
                ? strings.t("editor.parentCategory")
                : strings.t("editor.noRule")
        }
        var regex = String(rule.regex || "")
        if (!regex)
            return strings.t("editor.regexEmpty")
        var parts = [regex]
        if (Array.isArray(rule.select_keys) && rule.select_keys.length > 0)
            parts.push("[" + rule.select_keys.join(", ") + "]")
        if (rule.ignore_case === true)
            parts.push("i")
        return parts.join(" ")
    }

    function priorityOf(cat) {
        if (!cat || !cat.rule || cat.rule.type !== "regex")
            return null
        var value = cat.rule.priority !== undefined
            ? cat.rule.priority : cat.rule.weight
        return typeof value === "number" && Number.isInteger(value)
            ? value : null
    }

    function ownScore(cat) {
        if (!cat || !cat.data || cat.data.score === undefined
                || cat.data.score === null)
            return null
        var score = CategoryStore.parseCategoryScore(cat.data.score)
        return score !== undefined ? score : null
    }

    function scoreText(score) {
        return (score > 0 ? "+" : "") + String(score)
    }

    function selectSet(id) {
        if (!editor.draft || editor.activeSetId === id
                && editor.draft.activeIds.length === 1)
            return
        editor.draft = Object.assign({},
            CategoryStore.switchSet(editor.draft, id), { dirty: true })
        editor.confirmDeleteSet = false
        editor.confirmDeleteCategory = false
        editor.resetExpanded()
        editor.refreshTree()
        editor.message = ""
    }

    function createNewSet() {
        var name = editor.newSetName.trim()
        var result = CategoryStore.createSet(editor.draft, name)
        if (!result.ok) {
            editor.newSetError = result.error === "setExists"
                ? strings.t("editor.setExists") : strings.t("editor.setNameEmpty")
            return
        }
        editor.draft = result.state
        editor.addingSet = false
        editor.newSetName = ""
        editor.newSetError = ""
        editor.confirmDeleteSet = false
        editor.resetExpanded()
        editor.refreshTree()
        editor.message = ""
    }

    function deleteCurrentSet() {
        if (!editor.draft)
            return
        if (!editor.confirmDeleteSet) {
            editor.confirmDeleteSet = true
            return
        }
        var result = CategoryStore.deleteSet(editor.draft, editor.activeSetId)
        editor.confirmDeleteSet = false
        if (!result.ok)
            return
        editor.draft = result.state
        editor.resetExpanded()
        editor.refreshTree()
        editor.message = ""
    }

    function toggleExtraSet(id) {
        if (!editor.draft)
            return
        var enabled = editor.draft.activeIds.indexOf(id) === -1
        editor.draft = Object.assign({},
            CategoryStore.toggleExtraSet(editor.draft, id, enabled),
            { dirty: true })
        editor.refreshTree()
        editor.message = ""
    }

    function restoreDefaults() {
        if (!editor.draft)
            return
        editor.draft = CategoryStore.restoreDefaults(editor.draft)
        editor.resetExpanded()
        editor.refreshTree()
        editor.message = strings.t("editor.draftOnly")
        editor.messageError = false
    }

    function openExport() {
        if (!editor.draft)
            return
        editor.exportText = CategoryStore.exportJson(editor.draft, true)
        editor.message = ""
        editor.messageError = false
        editor.view = "export"
        editor.scrollTop()
    }

    function copyExport() {
        editor.message = ""
        editor.messageError = false
        clipProc.command = [
            "/bin/bash", "-c", 'printf "%s" "$1" | wl-copy',
            "bitacora", editor.exportText
        ]
        clipProc.running = true
    }

    function saveExportFile() {
        editor.dialogPurpose = "export"
        editor.pickOutput = ""
        dialogProc.command = [
            "zenity", "--file-selection", "--save", "--confirm-overwrite",
            "--title", strings.t("editor.exportTitle"),
            "--filename", Quickshell.env("HOME") + "/aw-category-export-"
                + (editor.activeSetId || "default") + ".json",
            "--file-filter=JSON | *.json"
        ]
        dialogProc.running = true
    }

    function openImport() {
        editor.importText = ""
        editor.importError = ""
        editor.importParsed = null
        editor.message = ""
        editor.messageError = false
        editor.view = "import"
        importArea.text = ""
        editor.scrollTop()
        Qt.callLater(editor.focusImportArea)
    }

    function updateImportPreview() {
        editor.importParsed = null
        editor.importError = ""
        if (!editor.importText.trim())
            return
        var result = CategoryStore.parseImportText(editor.importText)
        if (!result.ok) {
            if (result.error === "invalidJson")
                editor.importError = strings.t("editor.importInvalidJson")
            else if (result.error === "invalidFormat")
                editor.importError = strings.t("editor.importInvalidFormat")
            else
                editor.importError = strings.t("editor.importInvalidCategory")
            return
        }
        editor.importParsed = result
    }

    function pickImportFile() {
        editor.dialogPurpose = "import"
        editor.pickOutput = ""
        dialogProc.command = [
            "zenity", "--file-selection",
            "--title", strings.t("editor.importTitle"),
            "--file-filter=JSON | *.json"
        ]
        dialogProc.running = true
    }

    function readImportFile(path) {
        if (!path)
            return
        editor.lastDialogPath = path
        readProc.command = ["/bin/bash", "-c", 'cat "$1"', "bitacora", path]
        readProc.running = true
    }

    function writeExportFile(path) {
        if (!path)
            return
        editor.lastDialogPath = path
        writeProc.command = [
            "/bin/bash", "-c", 'printf "%s" "$2" > "$1"',
            "bitacora", path, editor.exportText
        ]
        writeProc.running = true
    }

    function applyImport(useReplace) {
        if (!editor.importParsed || !editor.draft)
            return
        if (useReplace) {
            editor.draft = CategoryStore.importReplace(editor.draft,
                editor.importParsed)
        } else {
            var result = CategoryStore.importAddOnTop(editor.draft,
                editor.importParsed)
            if (!result.ok) {
                editor.importError = strings.t("editor.importInvalidFormat")
                return
            }
            editor.draft = result.state
        }
        editor.draft = Object.assign({}, editor.draft, { dirty: true })
        editor.view = "list"
        editor.importParsed = null
        editor.importError = ""
        editor.resetExpanded()
        editor.refreshTree()
        editor.message = strings.t("editor.imported")
        editor.messageError = false
        editor.scrollTop()
    }

    // ---- Small UI building blocks ---------------------------------------
    component SoftButton: Rectangle {
        id: btn
        property string label: ""
        property string glyph: ""
        property bool primary: false
        property bool danger: false
        property bool compact: false
        property bool selected: false
        signal clicked()

        implicitHeight: Style.space(compact ? 22 : 28)
        implicitWidth: btnRow.implicitWidth + Style.space(compact ? 12 : 18)
        radius: Style.space(5)
        color: {
            if (selected)
                return Util.alpha(editor.accent, 0.24)
            if (primary)
                return Util.alpha(editor.accent,
                    btnMouse.pressed ? 0.42 : (btnMouse.containsMouse ? 0.30 : 0.22))
            if (danger)
                return Util.alpha(editor.urgent,
                    btnMouse.containsMouse ? 0.24 : 0.13)
            if (btnMouse.containsMouse)
                return Util.alpha(editor.textColor, 0.12)
            return editor.trackColor
        }
        border.width: primary || selected ? 1 : 0
        border.color: primary ? Util.alpha(editor.accent, 0.55)
            : Util.alpha(editor.accent, 0.45)
        opacity: btn.enabled ? 1.0 : 0.45

        RowLayout {
            id: btnRow
            anchors.centerIn: parent
            spacing: Style.space(4)
            Text {
                visible: btn.glyph.length > 0
                textFormat: Text.PlainText
                text: btn.glyph
                color: btn.danger ? editor.urgent : editor.textColor
                font.family: Style.font.family
                font.pixelSize: Style.font.bodySmall
                font.bold: true
            }
            Text {
                visible: btn.label.length > 0
                textFormat: Text.PlainText
                text: btn.label
                color: btn.danger ? editor.urgent : editor.textColor
                font.family: Style.font.family
                font.pixelSize: btn.compact
                    ? Style.font.caption : Style.font.bodySmall
                font.bold: btn.primary || btn.selected
            }
        }
        MouseArea {
            id: btnMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: btn.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
            onClicked: if (btn.enabled) btn.clicked()
        }
    }

    component ChoiceChip: SoftButton {
        selected: false
        compact: true
    }

    component ToggleRow: Item {
        id: toggle
        property string label: ""
        property bool checked: false
        signal toggled()
        implicitHeight: Style.space(22)
        implicitWidth: tRow.implicitWidth

        RowLayout {
            id: tRow
            anchors.verticalCenter: parent.verticalCenter
            spacing: Style.space(6)
            Rectangle {
                width: Style.space(14)
                height: width
                radius: Style.space(3)
                color: toggle.checked
                    ? Util.alpha(editor.accent, 0.9) : "transparent"
                border.width: 1
                border.color: toggle.checked
                    ? editor.accent : Util.alpha(editor.dimText, 0.75)
                Text {
                    anchors.centerIn: parent
                    visible: toggle.checked
                    textFormat: Text.PlainText
                    text: "✓"
                    color: Commons.Color.popups.background
                    font.family: Style.font.family
                    font.pixelSize: Style.font.caption
                    font.bold: true
                }
            }
            Text {
                textFormat: Text.PlainText
                text: toggle.label
                color: editor.textColor
                font.family: Style.font.family
                font.pixelSize: Style.font.bodySmall
            }
        }
        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: toggle.toggled()
        }
    }

    component FieldLabel: Text {
        textFormat: Text.PlainText
        color: editor.dimText
        font.family: Style.font.family
        font.pixelSize: Style.font.caption
        font.bold: true
    }

    component StyledField: Rectangle {
        id: field
        property alias text: input.text
        property alias inputItem: input
        property string placeholder: ""
        property string prefix: ""
        property bool mono: false
        property bool invalid: false
        property bool numeric: false
        signal edited(string value)
        signal accepted()

        implicitHeight: Style.space(30)
        implicitWidth: Style.space(120)
        radius: Style.space(5)
        color: editor.trackColor
        border.width: input.activeFocus || invalid ? 1 : 0
        border.color: invalid ? editor.urgent : editor.accent

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: Style.space(8)
            anchors.rightMargin: Style.space(8)
            spacing: Style.space(4)
            Text {
                visible: field.prefix.length > 0
                textFormat: Text.PlainText
                text: field.prefix
                color: editor.dimText
                font.family: Style.font.family
                font.pixelSize: Style.font.bodySmall
                font.bold: true
            }
            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
                TextInput {
                    id: input
                    anchors.fill: parent
                    verticalAlignment: TextInput.AlignVCenter
                    color: editor.textColor
                    selectionColor: Util.alpha(editor.accent, 0.45)
                    selectedTextColor: editor.textColor
                    font.family: field.mono ? "monospace" : Style.font.family
                    font.pixelSize: Style.font.bodySmall
                    clip: true
                    selectByMouse: true
                    inputMethodHints: field.numeric
                        ? Qt.ImhFormattedNumbersOnly : Qt.ImhNone
                    onTextEdited: field.edited(input.text)
                    onAccepted: field.accepted()
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: input.text.length === 0 && !input.activeFocus
                    textFormat: Text.PlainText
                    text: field.placeholder
                    color: Util.alpha(editor.dimText, 0.7)
                    font.family: field.mono ? "monospace" : Style.font.family
                    font.pixelSize: Style.font.bodySmall
                    elide: Text.ElideRight
                    width: parent.width
                }
            }
        }
    }

    component ErrorText: Text {
        visible: text.length > 0
        width: parent ? parent.width : implicitWidth
        textFormat: Text.PlainText
        color: editor.urgent
        font.family: Style.font.family
        font.pixelSize: Style.font.caption
        wrapMode: Text.Wrap
    }

    component HintText: Text {
        width: parent ? parent.width : implicitWidth
        textFormat: Text.PlainText
        color: editor.dimText
        font.family: Style.font.family
        font.pixelSize: Style.font.caption
        wrapMode: Text.Wrap
    }

    component RuleLine: Rectangle {
        width: parent ? parent.width : 1
        height: Style.space(1)
        color: Util.alpha(editor.textColor, 0.08)
    }

    // ---- External helpers -----------------------------------------------
    Process {
        id: clipProc
        running: false
        command: []
        stderr: StdioCollector {
            waitForEnd: true
            onStreamFinished: editor.clipError = String(text || "")
        }
        onExited: function (exitCode) {
            if (exitCode === 0) {
                editor.message = strings.t("editor.copied")
                editor.messageError = false
            } else {
                editor.message = editor.clipError.trim() || "wl-copy failed"
                editor.messageError = true
            }
        }
    }

    Process {
        id: dialogProc
        running: false
        command: []
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: editor.pickOutput = String(text || "")
        }
        onExited: function (exitCode) {
            if (exitCode !== 0)
                return
            var path = editor.pickOutput.trim()
            if (editor.dialogPurpose === "export")
                editor.writeExportFile(path)
            else
                editor.readImportFile(path)
        }
    }

    Process {
        id: readProc
        running: false
        command: []
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: editor.readOutput = String(text || "")
        }
        onExited: function (exitCode) {
            if (exitCode !== 0) {
                editor.importError = strings.t("editor.importInvalidJson")
                return
            }
            editor.importText = editor.readOutput
            importArea.text = editor.importText
            editor.updateImportPreview()
        }
    }

    Process {
        id: writeProc
        running: false
        command: []
        stderr: StdioCollector {
            waitForEnd: true
            onStreamFinished: editor.writeError = String(text || "")
        }
        onExited: function (exitCode) {
            if (exitCode === 0) {
                editor.message = strings.t("editor.fileSaved")
                    .arg(Format.safeText(editor.lastDialogPath, 48))
                editor.messageError = false
            } else {
                editor.message = editor.writeError.trim()
                    || strings.t("editor.errGeneric")
                editor.messageError = true
            }
        }
    }

    Connections {
        target: editor.service
        function onCategoriesLoaded() {
            editor.loadedOnce = true
            if (editor.forceReload || !editor.draft || !editor.draft.dirty) {
                editor.forceReload = false
                editor.loadFromSettings(editor.service.awSettings)
            }
        }
        function onCategoriesSaved() {
            editor.awaitingSave = false
            editor.forceReload = false
            editor.loadFromSettings(editor.service.awSettings)
            editor.message = strings.t("editor.saved")
            editor.messageError = false
            if (editor.service && typeof editor.service.refresh === "function")
                editor.service.refresh()
        }
        function onCategoriesSavingChanged() {
            if (editor.service && !editor.service.categoriesSaving
                    && editor.awaitingSave && editor.service.categoriesError) {
                editor.awaitingSave = false
                editor.message = strings.t("editor.saveError") + ": "
                    + Format.safeText(editor.service.categoriesError, 200)
                editor.messageError = true
            }
        }
    }

    Component.onCompleted: {
        if (!editor.service) {
            editor.draft = CategoryStore.loadState({})
            editor.resetExpanded()
            editor.refreshTree()
        }
    }

    // ---- Layout ---------------------------------------------------------
    Column {
        id: editorLayout
        width: parent.width
        spacing: Style.space(8)

        RowLayout {
            id: header
            width: parent.width
            spacing: Style.space(8)

            Rectangle {
                Layout.preferredWidth: Style.space(26)
                Layout.preferredHeight: Style.space(26)
                radius: Style.space(6)
                color: backMouse.containsMouse ? editor.trackColor : "transparent"
                Text {
                    anchors.centerIn: parent
                    textFormat: Text.PlainText
                    text: "←"
                    color: editor.textColor
                    font.family: Style.font.family
                    font.pixelSize: Style.font.body
                    font.bold: true
                }
                MouseArea {
                    id: backMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: editor.goBack()
                }
            }

            Text {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: editor.titleText
                color: editor.textColor
                font.family: Style.font.family
                font.pixelSize: Style.font.body
                font.bold: true
                elide: Text.ElideRight
            }

            SoftButton {
                visible: editor.view === "list"
                compact: true
                label: editor.service && editor.service.categoriesSaving
                    ? strings.t("editor.saving") : strings.t("editor.save")
                enabled: !!editor.draft && editor.draft.dirty
                    && !!editor.service && !editor.service.categoriesLoading
                    && !editor.service.categoriesSaving && !editor.awaitingSave
                primary: true
                onClicked: editor.saveDraft()
            }
            SoftButton {
                visible: editor.view === "edit"
                compact: true
                label: strings.t("editor.apply")
                enabled: editor.formValid
                primary: true
                onClicked: editor.applyForm()
            }
        }

        Rectangle {
            visible: editor.bannerText.length > 0
            width: parent.width
            height: bannerTextItem.implicitHeight + Style.space(12)
            radius: Style.space(5)
            color: editor.bannerIsError
                ? Util.alpha(editor.urgent, 0.14)
                : Util.alpha(editor.accent, 0.12)
            border.width: 1
            border.color: editor.bannerIsError
                ? Util.alpha(editor.urgent, 0.45)
                : Util.alpha(editor.accent, 0.35)
            Text {
                id: bannerTextItem
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: Style.space(8)
                anchors.rightMargin: Style.space(8)
                textFormat: Text.PlainText
                text: editor.bannerText
                color: editor.bannerIsError ? editor.urgent : editor.textColor
                font.family: Style.font.family
                font.pixelSize: Style.font.caption
                wrapMode: Text.Wrap
            }
        }

        Item {
            id: bodySlot
            width: parent.width
            implicitHeight: bodyFlick.height
            height: bodyFlick.height

            Flickable {
                id: bodyFlick
                width: parent.width
                height: Math.min(Math.max(1, bodyContent.implicitHeight),
                    editor.maxBodyHeight)
                contentWidth: width
                contentHeight: bodyContent.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                interactive: contentHeight > height

                ScrollBar.vertical: ScrollBar {
                    policy: bodyFlick.contentHeight > bodyFlick.height
                        ? ScrollBar.AlwaysOn : ScrollBar.AsNeeded
                    width: Style.space(4)
                    contentItem: Rectangle {
                        implicitWidth: Style.space(3)
                        radius: width / 2
                        color: Util.alpha(editor.textColor, 0.35)
                    }
                    background: Item {}
                }

                Column {
                    id: bodyContent
                    width: bodyFlick.width - Style.space(8)
                    spacing: Style.space(8)

                    // ---- Loading / load error --------------------------
                    Column {
                        visible: !editor.draft
                        width: parent.width
                        spacing: Style.space(8)
                        Item { width: 1; height: Style.space(16) }
                        Text {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            textFormat: Text.PlainText
                            text: editor.strings.t("editor.loading")
                            color: editor.dimText
                            font.family: Style.font.family
                            font.pixelSize: Style.font.bodySmall
                            wrapMode: Text.Wrap
                        }
                        Column {
                            visible: !!editor.service
                                && editor.service.categoriesError.length > 0
                                && !editor.service.categoriesLoading
                            width: parent.width
                            spacing: Style.space(6)
                            Text {
                                width: parent.width
                                horizontalAlignment: Text.AlignHCenter
                                textFormat: Text.PlainText
                                text: editor.strings.t("editor.loadError")
                                color: editor.urgent
                                font.family: Style.font.family
                                font.pixelSize: Style.font.bodySmall
                                font.bold: true
                                wrapMode: Text.Wrap
                            }
                            Text {
                                width: parent.width
                                horizontalAlignment: Text.AlignHCenter
                                textFormat: Text.PlainText
                                text: !editor.service ? ""
                                    : Format.safeText(editor.service.categoriesError, 220)
                                color: editor.dimText
                                font.family: Style.font.family
                                font.pixelSize: Style.font.caption
                                wrapMode: Text.Wrap
                            }
                        }
                        RowLayout {
                            width: parent.width
                            Item { Layout.fillWidth: true }
                            SoftButton {
                                label: editor.strings.t("editor.retry")
                                onClicked: editor.reloadFromServer()
                            }
                            Item { Layout.fillWidth: true }
                        }
                    }

                    // ---- Category list ---------------------------------
                    Column {
                        visible: !!editor.draft && editor.view === "list"
                        width: parent.width
                        spacing: Style.space(8)

                        // Category sets card
                        Rectangle {
                            width: parent.width
                            height: setsColumn.implicitHeight + Style.space(18)
                            radius: Style.space(6)
                            color: Util.alpha(editor.textColor, 0.04)

                            Column {
                                id: setsColumn
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.top: parent.top
                                anchors.leftMargin: Style.space(9)
                                anchors.rightMargin: Style.space(9)
                                anchors.topMargin: Style.space(9)
                                spacing: Style.space(6)

                                RowLayout {
                                    width: parent.width
                                    spacing: Style.space(6)
                                    FieldLabel {
                                        text: editor.strings.t("editor.categorySet")
                                    }
                                    Item { Layout.fillWidth: true }
                                    SoftButton {
                                        visible: editor.draft
                                            && editor.draft.sets.length > 1
                                        compact: true
                                        danger: true
                                        label: editor.confirmDeleteSet
                                            ? editor.strings.t("editor.confirmDeleteSet")
                                            : editor.strings.t("editor.deleteSet")
                                        onClicked: editor.deleteCurrentSet()
                                    }
                                    SoftButton {
                                        compact: true
                                        label: "+ " + editor.strings.t("editor.newSet")
                                        onClicked: {
                                            editor.addingSet = !editor.addingSet
                                            editor.newSetName = ""
                                            editor.newSetError = ""
                                            editor.confirmDeleteSet = false
                                            Qt.callLater(editor.focusNewSetField)
                                        }
                                    }
                                }

                                Flow {
                                    width: parent.width
                                    spacing: Style.space(5)
                                    Repeater {
                                        model: editor.draft ? editor.draft.sets : []
                                        ChoiceChip {
                                            label: modelData.id
                                            selected: modelData.id === editor.activeSetId
                                            onClicked: editor.selectSet(modelData.id)
                                        }
                                    }
                                }

                                RowLayout {
                                    visible: editor.addingSet
                                    width: parent.width
                                    spacing: Style.space(5)
                                    StyledField {
                                        id: newSetField
                                        Layout.fillWidth: true
                                        placeholder: editor.strings.t(
                                            "editor.setNamePlaceholder")
                                        text: editor.newSetName
                                        onEdited: function (v) {
                                            editor.newSetName = v
                                            editor.newSetError = ""
                                        }
                                        onAccepted: editor.createNewSet()
                                    }
                                    SoftButton {
                                        compact: true
                                        primary: true
                                        label: editor.strings.t("editor.createSet")
                                        onClicked: editor.createNewSet()
                                    }
                                    SoftButton {
                                        compact: true
                                        label: editor.strings.t("editor.cancel")
                                        onClicked: {
                                            editor.addingSet = false
                                            editor.newSetName = ""
                                            editor.newSetError = ""
                                        }
                                    }
                                }
                                ErrorText {
                                    text: editor.newSetError
                                }

                                RowLayout {
                                    visible: editor.otherSets.length > 0
                                    width: parent.width
                                    spacing: Style.space(5)
                                    FieldLabel {
                                        text: editor.strings.t("editor.alsoApply")
                                    }
                                    Flow {
                                        Layout.fillWidth: true
                                        spacing: Style.space(4)
                                        Repeater {
                                            model: editor.otherSets
                                            ChoiceChip {
                                                label: modelData.id
                                                selected: editor.draft
                                                    && editor.draft.activeIds
                                                        .indexOf(modelData.id) !== -1
                                                onClicked: editor.toggleExtraSet(modelData.id)
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // Toolbar
                        RowLayout {
                            width: parent.width
                            spacing: Style.space(5)
                            Item { Layout.fillWidth: true }
                            SoftButton {
                                compact: true
                                label: editor.strings.t("editor.restoreDefaults")
                                onClicked: editor.restoreDefaults()
                            }
                            SoftButton {
                                compact: true
                                label: editor.strings.t("editor.import")
                                onClicked: editor.openImport()
                            }
                            SoftButton {
                                compact: true
                                label: editor.strings.t("editor.export")
                                onClicked: editor.openExport()
                            }
                        }

                        // Unsaved changes strip
                        Rectangle {
                            visible: !!editor.draft && editor.draft.dirty
                            width: parent.width
                            height: Style.space(30)
                            radius: Style.space(5)
                            color: Util.alpha(editor.accent, 0.10)
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: Style.space(8)
                                anchors.rightMargin: Style.space(6)
                                spacing: Style.space(6)
                                Rectangle {
                                    width: Style.space(6)
                                    height: width
                                    radius: width / 2
                                    color: editor.accent
                                }
                                Text {
                                    Layout.fillWidth: true
                                    textFormat: Text.PlainText
                                    text: editor.strings.t("editor.unsaved")
                                    color: editor.textColor
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.bodySmall
                                    font.bold: true
                                }
                                SoftButton {
                                    compact: true
                                    label: editor.strings.t("editor.discard")
                                    onClicked: editor.discardDraft()
                                }
                            }
                        }

                        // Empty state
                        Rectangle {
                            visible: editor.rows.length === 0
                            width: parent.width
                            height: Style.space(44)
                            radius: Style.space(6)
                            color: editor.trackColor
                            Text {
                                anchors.centerIn: parent
                                textFormat: Text.PlainText
                                text: editor.strings.t("editor.empty")
                                color: editor.dimText
                                font.family: Style.font.family
                                font.pixelSize: Style.font.bodySmall
                            }
                        }

                        // Tree rows
                        Column {
                            visible: editor.rows.length > 0
                            width: parent.width
                            spacing: Style.space(2)
                            Repeater {
                                model: editor.rows
                                Rectangle {
                                    id: catRow
                                    width: parent.width
                                    height: Style.space(44)
                                    radius: Style.space(5)
                                    color: rowMouse.containsMouse
                                        ? editor.trackColor : "transparent"

                                    MouseArea {
                                        id: rowMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: editor.openEdit(modelData)
                                    }

                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: Style.space(4)
                                            + modelData.depth * Style.space(13)
                                        anchors.rightMargin: Style.space(3)
                                        spacing: Style.space(2)

                                        Rectangle {
                                            Layout.preferredWidth: Style.space(18)
                                            Layout.preferredHeight: Style.space(18)
                                            visible: modelData.hasChildren
                                            radius: Style.space(3)
                                            color: expandMouse.containsMouse
                                                ? editor.trackColor : "transparent"
                                            Text {
                                                anchors.centerIn: parent
                                                textFormat: Text.PlainText
                                                text: modelData.expanded ? "▾" : "▸"
                                                color: editor.dimText
                                                font.family: Style.font.family
                                                font.pixelSize: Style.font.bodySmall
                                            }
                                            MouseArea {
                                                id: expandMouse
                                                anchors.fill: parent
                                                hoverEnabled: true
                                                cursorShape: Qt.PointingHandCursor
                                                onClicked: editor.toggleExpanded(modelData)
                                            }
                                        }
                                        Item {
                                            Layout.preferredWidth: Style.space(18)
                                            Layout.preferredHeight: Style.space(18)
                                            visible: !modelData.hasChildren
                                        }

                                        Rectangle {
                                            Layout.preferredWidth: Style.space(12)
                                            Layout.preferredHeight: Style.space(12)
                                            radius: width / 2
                                            color: modelData.category.effective_color
                                                || editor.dimText
                                            border.width: modelData.category.own_color ? 0 : 1
                                            border.color: modelData.category.effective_color
                                                ? Util.alpha(editor.textColor, 0.35)
                                                : Util.alpha(editor.dimText, 0.7)
                                        }

                                        Column {
                                            Layout.fillWidth: true
                                            spacing: 0
                                            Text {
                                                width: parent.width
                                                textFormat: Text.PlainText
                                                text: Format.safeText(
                                                    modelData.category.subname, 40)
                                                color: editor.textColor
                                                font.family: Style.font.family
                                                font.pixelSize: Style.font.bodySmall
                                                font.bold: true
                                                elide: Text.ElideRight
                                            }
                                            Text {
                                                width: parent.width
                                                textFormat: Text.PlainText
                                                text: Format.safeText(
                                                    editor.ruleSummary(
                                                        modelData.category), 64)
                                                color: editor.dimText
                                                font.family: Style.font.family
                                                font.pixelSize: Style.font.caption
                                                elide: Text.ElideRight
                                            }
                                        }

                                        Text {
                                            visible: editor.ownScore(
                                                modelData.category) !== null
                                            textFormat: Text.PlainText
                                            text: {
                                                var s = editor.ownScore(
                                                    modelData.category)
                                                return s === null ? ""
                                                    : editor.scoreText(s)
                                            }
                                            color: {
                                                var s = editor.ownScore(
                                                    modelData.category)
                                                return s !== null && s > 0
                                                    ? editor.good
                                                    : (s !== null && s < 0
                                                        ? editor.urgent : editor.dimText)
                                            }
                                            font.family: Style.font.family
                                            font.pixelSize: Style.font.caption
                                            font.bold: true
                                        }
                                        Text {
                                            visible: editor.priorityOf(
                                                modelData.category) !== null
                                            textFormat: Text.PlainText
                                            text: {
                                                var p = editor.priorityOf(
                                                    modelData.category)
                                                return p === null ? ""
                                                    : editor.strings.t(
                                                        "editor.priorityBadge").arg(p)
                                            }
                                            color: editor.dimText
                                            font.family: Style.font.family
                                            font.pixelSize: Style.font.caption
                                        }

                                        SoftButton {
                                            compact: true
                                            glyph: "✎"
                                            onClicked: editor.openEdit(modelData)
                                        }
                                        SoftButton {
                                            visible: modelData.depth === 0
                                            compact: true
                                            glyph: "+"
                                            onClicked: editor.openNew(
                                                modelData.category.name)
                                        }
                                    }
                                }
                            }
                        }

                        // Add category button
                        Rectangle {
                            width: parent.width
                            height: Style.space(32)
                            radius: Style.space(5)
                            color: addMouse.containsMouse
                                ? Util.alpha(editor.accent, 0.12) : "transparent"
                            border.width: 1
                            border.color: Util.alpha(editor.dimText, 0.35)
                            RowLayout {
                                anchors.centerIn: parent
                                spacing: Style.space(5)
                                Text {
                                    textFormat: Text.PlainText
                                    text: "+"
                                    color: editor.accent
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.body
                                    font.bold: true
                                }
                                Text {
                                    textFormat: Text.PlainText
                                    text: editor.strings.t("editor.addParent")
                                    color: editor.textColor
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.bodySmall
                                }
                            }
                            MouseArea {
                                id: addMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: editor.openNew([])
                            }
                        }

                        HintText {
                            text: editor.strings.t("editor.draftOnly")
                        }
                    }

                    // ---- Edit form -------------------------------------
                    Column {
                        visible: !!editor.draft && editor.view === "edit"
                            && !!editor.form
                        width: parent.width
                        spacing: Style.space(8)

                        ErrorText {
                            text: editor.formErrorText(editor.formError)
                        }

                        Column {
                            width: parent.width
                            spacing: Style.space(4)
                            FieldLabel {
                                text: editor.strings.t("editor.name")
                            }
                            StyledField {
                                id: nameField
                                width: parent.width
                                text: editor.form ? editor.form.name : ""
                                placeholder: editor.strings.t("editor.namePlaceholder")
                                onEdited: function (v) {
                                    editor.setForm("name", v)
                                }
                                onAccepted: editor.applyForm()
                            }
                        }

                        Column {
                            visible: editor.formIsChild
                            width: parent.width
                            spacing: Style.space(4)
                            FieldLabel {
                                text: editor.strings.t("editor.parent")
                            }
                            Rectangle {
                                width: parent.width
                                height: Style.space(30)
                                radius: Style.space(5)
                                color: parentMouse.containsMouse
                                    ? Util.alpha(editor.textColor, 0.14)
                                    : editor.trackColor
                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: Style.space(8)
                                    anchors.rightMargin: Style.space(8)
                                    spacing: Style.space(6)
                                    Text {
                                        Layout.fillWidth: true
                                        textFormat: Text.PlainText
                                        text: editor.parentLabel()
                                        color: editor.textColor
                                        font.family: Style.font.family
                                        font.pixelSize: Style.font.bodySmall
                                        elide: Text.ElideRight
                                    }
                                    Text {
                                        textFormat: Text.PlainText
                                        text: editor.parentPickerOpen ? "▴" : "▾"
                                        color: editor.dimText
                                        font.family: Style.font.family
                                        font.pixelSize: Style.font.caption
                                    }
                                }
                                MouseArea {
                                    id: parentMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: editor.parentPickerOpen =
                                        !editor.parentPickerOpen
                                }
                            }
                            Rectangle {
                                visible: editor.parentPickerOpen
                                width: parent.width
                                height: parentList.implicitHeight + Style.space(8)
                                radius: Style.space(5)
                                color: Util.alpha(editor.textColor, 0.06)
                                border.width: 1
                                border.color: Util.alpha(editor.accent, 0.35)
                                Column {
                                    id: parentList
                                    anchors.left: parent.left
                                    anchors.right: parent.right
                                    anchors.top: parent.top
                                    anchors.margins: Style.space(4)
                                    spacing: 0
                                    Repeater {
                                        model: editor.parentOptions
                                        Rectangle {
                                            width: parent.width
                                            height: Style.space(26)
                                            radius: Style.space(4)
                                            color: {
                                                var current = editor.form
                                                    && editor.form.parent
                                                    ? editor.form.parent.join("\u001f") : ""
                                                var same = modelData.name.join("\u001f")
                                                    === current
                                                if (same)
                                                    return Util.alpha(
                                                        editor.accent, 0.22)
                                                return optMouse.containsMouse
                                                    ? editor.trackColor
                                                    : "transparent"
                                            }
                                            Text {
                                                anchors.verticalCenter: parent.verticalCenter
                                                anchors.left: parent.left
                                                anchors.right: parent.right
                                                anchors.leftMargin: Style.space(7)
                                                anchors.rightMargin: Style.space(7)
                                                textFormat: Text.PlainText
                                                text: modelData.label
                                                color: editor.textColor
                                                font.family: Style.font.family
                                                font.pixelSize: Style.font.bodySmall
                                                elide: Text.ElideRight
                                            }
                                            MouseArea {
                                                id: optMouse
                                                anchors.fill: parent
                                                hoverEnabled: true
                                                cursorShape: Qt.PointingHandCursor
                                                onClicked: {
                                                    editor.setForm("parent",
                                                        modelData.name.slice())
                                                    editor.parentPickerOpen = false
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        RuleLine {}

                        Column {
                            width: parent.width
                            spacing: Style.space(6)
                            FieldLabel {
                                text: editor.strings.t("editor.rule")
                            }
                            HintText {
                                visible: !editor.formIsChild
                                text: editor.strings.t("editor.parentNoRuleHint")
                            }

                            Column {
                                visible: editor.formIsChild
                                width: parent.width
                                spacing: Style.space(5)

                                FieldLabel {
                                    text: editor.strings.t("editor.regex")
                                }
                                StyledField {
                                    width: parent.width
                                    mono: true
                                    text: editor.form.regex
                                    placeholder: editor.strings.t(
                                        "editor.regexPlaceholder")
                                    invalid: editor.formIsChild
                                        && editor.form.regex.length > 0
                                        && !CategoryStore.validateRegex(
                                            editor.form.regex)
                                    onEdited: function (v) {
                                        editor.setForm("regex", v)
                                    }
                                }
                                HintText {
                                    visible: editor.form.regex.length > 0
                                        && CategoryStore.validateRegex(
                                            editor.form.regex)
                                        && CategoryStore.isRegexBroad(
                                            editor.form.regex)
                                    text: editor.strings.t("editor.regexBroad")
                                    color: editor.warning
                                }

                                ToggleRow {
                                    label: editor.strings.t("editor.ignoreCase")
                                    checked: editor.form.ignoreCase
                                    onToggled: editor.setForm("ignoreCase",
                                        !editor.form.ignoreCase)
                                }

                                FieldLabel {
                                    text: editor.strings.t("editor.matchFields")
                                }
                                RowLayout {
                                    spacing: Style.space(5)
                                    ChoiceChip {
                                        label: editor.strings.t("editor.fieldApp")
                                        selected: editor.form.matchFields
                                            && editor.form.matchFields
                                                .indexOf("app") !== -1
                                        onClicked: editor.toggleMatchField("app")
                                    }
                                    ChoiceChip {
                                        label: editor.strings.t("editor.fieldTitle")
                                        selected: editor.form.matchFields
                                            && editor.form.matchFields
                                                .indexOf("title") !== -1
                                        onClicked: editor.toggleMatchField("title")
                                    }
                                }
                                HintText {
                                    text: editor.strings.t("editor.matchFieldsHint")
                                }

                                FieldLabel {
                                    text: editor.strings.t("editor.priority")
                                }
                                StyledField {
                                    width: parent.width
                                    numeric: true
                                    prefix: "P"
                                    text: editor.form.priority
                                    placeholder: "auto"
                                    invalid: editor.form.priority.trim().length > 0
                                        && CategoryStore.parsePriority(
                                            editor.form.priority) === undefined
                                    onEdited: function (v) {
                                        editor.setForm("priority", v)
                                    }
                                }
                                HintText {
                                    text: editor.strings.t("editor.priorityHint")
                                }
                            }
                        }

                        RuleLine {}

                        Column {
                            width: parent.width
                            spacing: Style.space(5)
                            FieldLabel {
                                text: editor.strings.t("editor.color")
                            }
                            ToggleRow {
                                visible: editor.formIsChild
                                label: editor.strings.t("editor.inheritColor")
                                checked: editor.form.inheritColor
                                onToggled: editor.setForm("inheritColor",
                                    !editor.form.inheritColor)
                            }
                            RowLayout {
                                visible: editor.formIsChild
                                    && editor.form.inheritColor
                                    && !!editor.form.inheritedColor
                                spacing: Style.space(6)
                                Rectangle {
                                    Layout.preferredWidth: Style.space(13)
                                    Layout.preferredHeight: Style.space(13)
                                    radius: width / 2
                                    color: editor.form.inheritedColor
                                        || editor.dimText
                                    border.width: 1
                                    border.color: Util.alpha(editor.textColor, 0.35)
                                }
                                Text {
                                    textFormat: Text.PlainText
                                    text: editor.form.inheritedColor
                                        ? String(editor.form.inheritedColor) : ""
                                    color: editor.dimText
                                    font.family: "monospace"
                                    font.pixelSize: Style.font.caption
                                }
                            }
                            Column {
                                visible: !editor.formIsChild
                                    || !editor.form.inheritColor
                                width: parent.width
                                spacing: Style.space(5)
                                RowLayout {
                                    width: parent.width
                                    spacing: Style.space(6)
                                    Rectangle {
                                        Layout.preferredWidth: Style.space(30)
                                        Layout.preferredHeight: Style.space(30)
                                        radius: Style.space(6)
                                        color: CategoryStore.validColor(
                                            editor.form.color)
                                            ? editor.form.color : editor.trackColor
                                        border.width: 1
                                        border.color: Util.alpha(editor.dimText, 0.5)
                                    }
                                    StyledField {
                                        Layout.fillWidth: true
                                        mono: true
                                        text: editor.form.color
                                        placeholder: "#7aa2f7"
                                        invalid: !CategoryStore.validColor(
                                            editor.form.color)
                                        onEdited: function (v) {
                                            editor.setForm("color", v)
                                        }
                                    }
                                }
                                Flow {
                                    width: parent.width
                                    spacing: Style.space(5)
                                    Repeater {
                                        model: editor.palette
                                        Rectangle {
                                            width: Style.space(21)
                                            height: width
                                            radius: Style.space(5)
                                            color: modelData
                                            border.width: editor.form.color
                                                && String(editor.form.color)
                                                    .toLowerCase()
                                                    === modelData.toLowerCase()
                                                ? 2 : 0
                                            border.color: editor.textColor
                                            MouseArea {
                                                anchors.fill: parent
                                                cursorShape: Qt.PointingHandCursor
                                                onClicked: editor.setForm(
                                                    "color", modelData)
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        RuleLine {}

                        Column {
                            width: parent.width
                            spacing: Style.space(5)
                            FieldLabel {
                                text: editor.strings.t("editor.score")
                            }
                            ToggleRow {
                                visible: editor.formIsChild
                                label: editor.strings.t("editor.inheritScore")
                                checked: editor.form.inheritScore
                                onToggled: editor.setForm("inheritScore",
                                    !editor.form.inheritScore)
                            }
                            Column {
                                visible: !editor.formIsChild
                                    || !editor.form.inheritScore
                                width: parent.width
                                spacing: Style.space(4)
                                StyledField {
                                    width: parent.width
                                    text: editor.form.score
                                    placeholder: editor.strings.t(
                                        "editor.scorePlaceholder")
                                    invalid: editor.form.score !== ""
                                        && CategoryStore.parseCategoryScore(
                                            editor.form.score) === undefined
                                    onEdited: function (v) {
                                        editor.setForm("score", v)
                                    }
                                }
                                HintText {
                                    text: editor.formIsChild
                                        ? editor.strings.t("editor.scoreHint")
                                        : editor.strings.t("editor.scoreParentHint")
                                }
                            }
                        }

                        RuleLine {}

                        Column {
                            visible: editor.formIsChild
                            width: parent.width
                            spacing: Style.space(4)
                            ToggleRow {
                                label: editor.strings.t("editor.ignoreTotals")
                                checked: editor.form.ignore
                                onToggled: editor.setForm("ignore",
                                    !editor.form.ignore)
                            }
                            HintText {
                                text: editor.strings.t("editor.ignoreTotalsHint")
                            }
                        }

                        RuleLine {}

                        RowLayout {
                            width: parent.width
                            spacing: Style.space(6)
                            SoftButton {
                                visible: !!editor.editingOldKey
                                danger: true
                                compact: true
                                label: editor.confirmDeleteCategory
                                    ? editor.strings.t("editor.confirmDelete")
                                    : editor.strings.t("editor.delete")
                                onClicked: editor.deleteEditingCategory()
                            }
                            Item { Layout.fillWidth: true }
                            SoftButton {
                                compact: true
                                label: editor.strings.t("editor.cancel")
                                onClicked: editor.goBack()
                            }
                            SoftButton {
                                compact: true
                                primary: true
                                label: editor.strings.t("editor.apply")
                                enabled: editor.formValid
                                onClicked: editor.applyForm()
                            }
                        }
                        HintText {
                            text: editor.strings.t("editor.draftOnly")
                        }
                    }

                    // ---- Export ----------------------------------------
                    Column {
                        visible: editor.view === "export"
                        width: parent.width
                        spacing: Style.space(8)
                        HintText {
                            text: editor.strings.t("editor.exportHint")
                        }
                        RowLayout {
                            width: parent.width
                            spacing: Style.space(6)
                            SoftButton {
                                compact: true
                                primary: true
                                label: editor.strings.t("editor.copy")
                                onClicked: editor.copyExport()
                            }
                            SoftButton {
                                compact: true
                                label: editor.strings.t("editor.saveFile")
                                onClicked: editor.saveExportFile()
                            }
                            Item { Layout.fillWidth: true }
                            SoftButton {
                                compact: true
                                label: editor.strings.t("editor.cancel")
                                onClicked: editor.goBack()
                            }
                        }
                        Rectangle {
                            width: parent.width
                            height: exportArea.implicitHeight + Style.space(16)
                            radius: Style.space(6)
                            color: editor.trackColor
                            TextArea {
                                id: exportArea
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.top: parent.top
                                anchors.margins: Style.space(8)
                                readOnly: true
                                selectByMouse: true
                                textFormat: TextEdit.PlainText
                                wrapMode: TextEdit.WrapAnywhere
                                text: editor.exportText
                                color: editor.textColor
                                selectionColor: Util.alpha(editor.accent, 0.45)
                                selectedTextColor: editor.textColor
                                font.family: "monospace"
                                font.pixelSize: Style.font.caption
                                background: null
                                padding: 0
                            }
                        }
                    }

                    // ---- Import ----------------------------------------
                    Column {
                        visible: editor.view === "import"
                        width: parent.width
                        spacing: Style.space(8)
                        HintText {
                            text: editor.strings.t("editor.importHint")
                        }
                        RowLayout {
                            width: parent.width
                            spacing: Style.space(6)
                            SoftButton {
                                compact: true
                                label: editor.strings.t("editor.pickFile")
                                onClicked: editor.pickImportFile()
                            }
                            Item { Layout.fillWidth: true }
                        }
                        Rectangle {
                            width: parent.width
                            height: importArea.implicitHeight + Style.space(16)
                            radius: Style.space(6)
                            color: editor.trackColor
                            border.width: editor.importError.length > 0 ? 1 : 0
                            border.color: editor.urgent
                            TextArea {
                                id: importArea
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.top: parent.top
                                anchors.margins: Style.space(8)
                                height: Math.max(Style.space(120), implicitHeight)
                                selectByMouse: true
                                textFormat: TextEdit.PlainText
                                wrapMode: TextEdit.WrapAnywhere
                                placeholderText: editor.strings.t(
                                    "editor.importPlaceholder")
                                color: editor.textColor
                                selectionColor: Util.alpha(editor.accent, 0.45)
                                selectedTextColor: editor.textColor
                                font.family: "monospace"
                                font.pixelSize: Style.font.caption
                                background: null
                                padding: 0
                                onTextChanged: {
                                    if (editor.view !== "import")
                                        return
                                    if (editor.importText !== text) {
                                        editor.importText = text
                                        editor.updateImportPreview()
                                    }
                                }
                            }
                        }
                        ErrorText {
                            text: editor.importError
                        }
                        Text {
                            visible: !!editor.importParsed
                            width: parent.width
                            textFormat: Text.PlainText
                            text: editor.importParsed
                                ? editor.strings.t("editor.importPreview")
                                    .arg(editor.importParsed.categories.length)
                                    .arg(editor.importParsed.id
                                        ? '"' + editor.importParsed.id + '"'
                                        : editor.strings.t("editor.importCurrentSet"))
                                : ""
                            color: editor.good
                            font.family: Style.font.family
                            font.pixelSize: Style.font.caption
                            wrapMode: Text.Wrap
                        }
                        HintText {
                            visible: !!editor.importParsed
                                && !editor.importParsed.id
                            text: editor.strings.t("editor.importLegacyHint")
                        }
                        RowLayout {
                            width: parent.width
                            spacing: Style.space(6)
                            SoftButton {
                                compact: true
                                primary: true
                                enabled: !!editor.importParsed
                                label: editor.strings.t("editor.replaceSet")
                                onClicked: editor.applyImport(true)
                            }
                            SoftButton {
                                compact: true
                                enabled: !!editor.importParsed
                                    && !!editor.importParsed.id
                                label: editor.strings.t("editor.addOnTop")
                                onClicked: editor.applyImport(false)
                            }
                            Item { Layout.fillWidth: true }
                            SoftButton {
                                compact: true
                                label: editor.strings.t("editor.cancel")
                                onClicked: editor.goBack()
                            }
                        }
                    }
                }
            }
        }
    }

    implicitHeight: editorLayout.implicitHeight
    height: implicitHeight
    implicitWidth: editorLayout.implicitWidth
}
