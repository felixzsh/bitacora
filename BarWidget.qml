import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "js/Format.js" as Format
import "js/Sunburst.js" as Sunburst
import "js/Chart.js" as Chart
import "js/Insights.js" as Insights

// Bar widget + popup panel for Focustime.
// All aggregation happens in the Rust helper; this file only renders data.
BarWidget {
    id: root
    moduleName: "felixzsh.focustime"

    readonly property var service: bar && bar.shell
        ? bar.shell.serviceFor(root.moduleName)
        : null
    readonly property string glyph: "󰔟"
    readonly property bool iconOnly: root.settingBool("iconOnly", false)

    property bool popupOpen: false
    property var insightPool: []
    property var insightCards: []
    property int insightPage: 0
    readonly property int insightPageSize: 2
    readonly property int insightPageCount: Insights.pageCount(
        root.insightPool, root.insightPageSize)
    readonly property bool opened: popupOpen

    function open() {
        popupOpen = true
    }

    function close() {
        popupOpen = false
    }

    function toggle() {
        popupOpen = !popupOpen
    }

    function settingBool(key, fallback) {
        var v = root.setting(key, fallback)
        return v === true || v === "true"
    }

    function syncSetting(key, value) {
        var entry = { id: root.moduleName }
        var base = root.settings && typeof root.settings === "object"
            ? root.settings : {}
        for (var k in base)
            if (k !== "id") entry[k] = base[k]
        entry[key] = value
        root.settings = entry
        if (root.bar && root.bar.shell
                && typeof root.bar.shell.updateEntryInline === "function")
            root.bar.shell.updateEntryInline(root.moduleName, entry)
    }

    onPopupOpenChanged: {
        if (root.service)
            root.service.panelOpen = root.popupOpen
        if (root.popupOpen)
            root.refreshInsights()
    }
    onServiceChanged: if (root.service) root.service.panelOpen = root.popupOpen
    Component.onCompleted: {
        if (root.service)
            root.service.panelOpen = root.popupOpen
        root.refreshInsights()
    }

    Timer {
        id: insightTimer
        interval: 20000
        repeat: true
        running: root.popupOpen && root.dataVisible
            && root.insightPageCount > 1
        onTriggered: root.shiftInsightPage(1)
    }

    Translations {
        id: strings
        directory: Qt.resolvedUrl("i18n")
    }

    readonly property color textColor: Commons.Color.popups.text
    readonly property color dimText: Util.alpha(Commons.Color.popups.text, 0.65)
    readonly property color trackColor: Util.alpha(Commons.Color.popups.text, 0.10)

    readonly property var report: root.service && root.service.report
        ? root.service.report : root.previewReport
    // Optional report for `omarchy agent look plugin` previews when no
    // service is loaded (the screenshot harness has no service host).
    property var previewReport: null
    readonly property var today: root.report && root.report.today
        ? root.report.today : null
    readonly property var plan: root.report && root.report.plan
        ? root.report.plan : null
    readonly property var planSessions: root.plan && root.plan.sessions
        ? root.plan.sessions : []
    readonly property var planOccurrences: root.plan && root.plan.occurrences
        ? root.plan.occurrences : []
    readonly property var planActive: root.plan && root.plan.active
        ? root.plan.active : null
    readonly property var planSelected: root.plan && root.plan.selected
        ? root.plan.selected : null
    readonly property var planSelectedBlocks:
        root.planSelected && root.planSelected.blocks
            ? root.planSelected.blocks : []
    readonly property bool planDayHasPlan: root.currentSource === null
        && (root.planSessions.length > 0
            || root.planOccurrences.length > 0)
    readonly property string planPrevKey: root.plan
        && root.plan.prev_key ? String(root.plan.prev_key) : ""
    readonly property string planNextKey: root.plan
        && root.plan.next_key ? String(root.plan.next_key) : ""
    readonly property var planBlock: {
        if (!root.planActive || !root.planActive.blocks)
            return null
        for (var i = 0; i < root.planActive.blocks.length; ++i) {
            var block = root.planActive.blocks[i]
            if (block && String(block.status || "") === "active")
                return block
        }
        return null
    }
    property double clockMs: Date.now()
    readonly property real planBlockElapsed: {
        if (!root.planBlock)
            return 0
        var start = Number(root.planBlock.started_ms || 0)
        if (start <= 0)
            return Number(root.planBlock.actual_seconds || 0)
        return Math.max(0, (root.clockMs - start) / 1000)
    }
    readonly property real planBlockPlanned: root.planBlock
        ? Number(root.planBlock.planned_seconds || 0) : 0
    readonly property real planBlockRemaining: Math.max(0,
        root.planBlockPlanned - root.planBlockElapsed)
    readonly property real planBlockOvertime: Math.max(0,
        root.planBlockElapsed - root.planBlockPlanned)
    readonly property bool planBlockOverdue: root.planBlockOvertime > 0
    readonly property string planBarTitleText: root.planActive
        ? Format.safeText(root.planActive.name || "", 400) : ""
    readonly property string planBarPlanText: root.planBarTitleText !== ""
        ? strings.t("widget.planName").arg(root.planBarTitleText) : ""
    readonly property string planBarBlockText: {
        if (!root.planBlock)
            return ""
        var name = Format.safeText(root.planBlock.name || "", 200)
        var elapsed = root.fmtDuration(root.planBlockElapsed)
        if (root.planBlockOverdue) {
            return strings.t("widget.blockOvertime")
                .arg(name).arg(elapsed)
                .arg(root.fmtDuration(root.planBlockOvertime))
        }
        return strings.t("widget.blockStatus")
            .arg(name).arg(elapsed)
            .arg(root.fmtDuration(root.planBlockRemaining))
    }
    readonly property string planBarTotalText:
        strings.t("widget.totalToday")
            .arg(root.fmtDuration(root.todayTotal))
    property int planBarIndex: 0
    readonly property var planBarItems: {
        if (!root.planActive)
            return []
        var out = []
        if (root.planBarPlanText !== "")
            out.push({ text: root.planBarPlanText, urgent: false })
        if (root.planBarBlockText !== ""
                && root.planBarBlockText !== root.planBarTitleText) {
            out.push({
                text: root.planBarBlockText,
                urgent: root.planBlockOverdue
            })
        }
        out.push({ text: root.planBarTotalText, urgent: false })
        return out
    }
    readonly property var planBarCurrentItem:
        root.planBarItems.length > 0
            ? root.planBarItems[
                root.planBarIndex % root.planBarItems.length]
            : null
    readonly property string planBarText: root.planBarCurrentItem
        ? root.planBarCurrentItem.text : ""
    readonly property bool planBarUrgent: root.planBarCurrentItem
        ? root.planBarCurrentItem.urgent === true : false
    readonly property bool showPlanBar: root.planBarText !== ""
        && !root.iconOnly && !root.vertical
    readonly property bool planBarAlternates: root.showPlanBar
        && root.planBarItems.length > 1
    readonly property real planBarMaxWidth: Style.space(380)
    readonly property real planBarWidth: {
        if (!root.showPlanBar)
            return -1
        var textWidth = Math.max(planTitleMetrics.advanceWidth,
            planBlockMetrics.advanceWidth,
            planTotalMetrics.advanceWidth)
        var natural = Style.spaceReal(8.5) * 2
            + planGlyphMetrics.advanceWidth + Style.space(6)
            + textWidth + 2
        return Math.min(root.planBarMaxWidth,
            Math.max(Style.space(48), natural))
    }
    onShowPlanBarChanged: {
        if (root.showPlanBar)
            return
        if (planBarSwapAnim)
            planBarSwapAnim.stop()
        root.planBarIndex = 0
        if (planBarTextItem)
            planBarTextItem.opacity = 1
    }
    // Set by clicking a sunburst arc; filters the ranked list only.
    property string categoryFilter: ""
    // Set by clicking an app row; switches the right column to Top titles.
    property string appFilter: ""
    property string appFilterColor: ""
    // Active source: "focus" is the base window/AFK timeline; any other id
    // comes from report.sources (independent watcher or metric source).
    property string activeSourceId: "focus"
    // Left visualisation view and right top field, kept separately for the
    // base source and the selected report source.
    property string baseView: "categories"
    property string sourceView: ""
    property string baseTopField: "app"
    property string sourceTopField: ""
    readonly property var selection: root.service ? root.service.selection : null
    readonly property var sources: root.report && root.report.sources
        && root.report.sources.length ? root.report.sources : []
    readonly property var currentSource: root.findSource(root.activeSourceId)
    readonly property var sourceOptions: {
        var out = []
        for (var i = 0; i < root.sources.length; ++i) {
            var source = root.sources[i] || {}
            out.push({
                value: String(source.id || "focus"),
                label: root.sourceWatcherName(source)
            })
        }
        return out
    }
    readonly property var stats: root.currentSource
        ? (root.currentSource.stats || null)
        : (root.selection ? root.selection : root.today)
    onStatsChanged: if (root.report) root.refreshInsights()
    onSourcesChanged: {
        if (root.activeSourceId !== "focus" && !root.currentSource) {
            root.activeSourceId = "focus"
            root.categoryFilter = ""
            root.appFilter = ""
            root.appFilterColor = ""
        }
    }
    readonly property var categories: root.currentSource
        ? root.sourceCategories(root.currentSource)
        : (root.stats && root.stats.categories ? root.stats.categories : [])
    readonly property string activeUnit: root.currentSource
        ? String(root.currentSource.unit || "duration") : "duration"
    readonly property string activeUnitLabel: root.currentSource
        ? root.sourceUnitLabel(root.currentSource) : ""
    readonly property var activeViews: {
        var out = []
        if (root.categories && root.categories.length > 0)
            out.push({
                value: "categories",
                label: root.viewLabel("categories")
            })
        return out
    }
    readonly property string viewMode: root.resolveViewMode()
    readonly property var activeDimensions: root.currentSource
        ? root.sourceDimensions(root.currentSource)
        : root.baseDimensions()
    readonly property var topOptions: {
        var out = []
        for (var i = 0; i < root.activeDimensions.length; ++i) {
            var dim = root.activeDimensions[i] || {}
            out.push({
                value: String(dim.key || ""),
                label: strings.t("sources.topField")
                    .arg(String(dim.label || dim.key || ""))
            })
        }
        return out
    }
    readonly property string topField: root.resolveTopField()
    readonly property var entries: root.currentSource
        ? root.sourceEntries(root.currentSource)
        : root.baseEntries(root.stats)
    readonly property real todayTotal: root.today
        ? Number(root.today.total_seconds || 0) : 0
    readonly property real statsTotal: root.stats
        ? Number(root.stats.total !== undefined ? root.stats.total
            : root.stats.total_seconds) || 0 : 0
    readonly property real productivityScore: root.stats
        && root.stats.productivity_score !== undefined
        && root.stats.productivity_score !== null
        ? Number(root.stats.productivity_score) || 0 : 0
    readonly property int rankedLimit: 20
    readonly property var topApps: Format.topApps(root.filteredApps,
        root.rankedLimit)
    readonly property real maxApp: root.filteredApps.length > 0
        ? Number(root.filteredApps[0].seconds || 0) : 0
    readonly property real otherSeconds: Format.restAppsSeconds(
        root.filteredApps, root.rankedLimit)
    readonly property int otherCount: Math.max(0,
        root.filteredApps.length - (root.topApps ? root.topApps.length : 0))
    readonly property var appList: {
        var out = []
        var top = root.topApps || []
        for (var i = 0; i < top.length; ++i)
            out.push(top[i])
        if (root.otherSeconds > 0)
            out.push({
                app: strings.t("panel.other") + " (" + root.otherCount + ")",
                seconds: root.otherSeconds,
                color: "",
                isOther: true
            })
        return out
    }
    readonly property real appRowMax: Math.max(root.maxApp, root.otherSeconds)
    readonly property var chart: root.currentSource
        ? (root.currentSource.chart || null)
        : (root.report && root.report.chart ? root.report.chart : null)
    readonly property var chartBars: root.chart && root.chart.bars
        ? root.chart.bars : []
    readonly property string chartView: root.chart && root.chart.view
        ? String(root.chart.view)
        : (root.service ? root.service.view : "day")
    readonly property real chartMax: {
        var max = 0
        for (var i = 0; i < root.chartBars.length; ++i) {
            var v = root.chartBarValue(root.chartBars[i])
            if (v > max)
                max = v
        }
        return max
    }
    readonly property int chartSpacing: root.chartView === "month"
        ? 1 : (root.chartView === "day" ? 2 : Style.space(6))
    readonly property int chartCurrentIndex: {
        for (var i = 0; i < root.chartBars.length; ++i)
            if (root.chartBars[i].is_current === true)
                return i
        return -1
    }
    readonly property real ringSize: Style.space(150)
    readonly property real ringOuterThickness: Style.space(15)
    readonly property real ringInnerThickness: Style.space(17)
    readonly property real ringGap: Style.space(3)
    readonly property real chartPlotHeight: Style.space(72)
    readonly property var chartStacks: {
        var out = []
        for (var i = 0; i < root.chartBars.length; ++i) {
            out.push(Chart.stack(root.chartBars[i], root.chartMax,
                root.chartPlotHeight, Commons.Color.accent))
        }
        return out
    }
    readonly property string activeChartMode: root.service
        ? String(root.service.view || "day")
        : (root.chart && root.chart.view ? String(root.chart.view) : "day")
    readonly property bool planChartMode: root.activeChartMode === "plan"
        && !!root.planSelected
    readonly property real planChartMax: {
        var max = 0
        for (var i = 0; i < root.planSelectedBlocks.length; ++i) {
            var block = root.planSelectedBlocks[i] || {}
            var planned = Number(block.planned_seconds) || 0
            var actual = Number(block.actual_seconds) || 0
            max = Math.max(max, planned, actual)
        }
        return max
    }
    readonly property var planStacks: {
        var out = []
        for (var i = 0; i < root.planSelectedBlocks.length; ++i) {
            var block = root.planSelectedBlocks[i] || {}
            out.push(Chart.stack({
                seconds: Number(block.actual_seconds) || 0,
                segments: block.categories || []
            }, root.planChartMax, root.chartPlotHeight, Commons.Color.accent))
        }
        return out
    }
    readonly property var chartActiveBars: root.planChartMode
        ? root.planSelectedBlocks : root.chartBars
    readonly property var chartActiveStacks: root.planChartMode
        ? root.planStacks : root.chartStacks
    readonly property real chartActiveMax: root.planChartMode
        ? root.planChartMax : root.chartMax
    readonly property real chartActiveSpacing: root.planChartMode
        ? Style.space(6) : root.chartSpacing
    readonly property bool showPlanNext: root.planChartMode
        && !!root.planSelected && root.planSelected.is_active === true
    readonly property var sunburstModel: Sunburst.build(
        root.categories, Commons.Color.accent)
    readonly property var sunburstParents: root.sunburstModel.parents
    readonly property bool sunburstVisible: root.statsTotal > 0
        && root.sunburstParents.length > 0
    readonly property string activeCategory: {
        if (!root.categoryFilter)
            return ""
        return Sunburst.find(root.sunburstModel, root.categoryFilter)
            ? root.categoryFilter : ""
    }
    readonly property var filteredApps: {
        var list = root.entries || []
        var cat = root.activeCategory
        var meta = cat ? root.categoryMeta(cat) : null
        var out = []
        for (var i = 0; i < list.length; ++i) {
            var item = list[i] || {}
            var rawLabel = String(item.app || "")
            var display = rawLabel.trim().length > 0
                ? rawLabel : strings.t("panel.untitled")
            var secs = Number(item.seconds) || 0
            var appEntry = null
            if (root.appFilter) {
                var appBreakdown = item.by_app || []
                for (var a = 0; a < appBreakdown.length; ++a) {
                    if (String(appBreakdown[a].app || "") === root.appFilter) {
                        appEntry = appBreakdown[a]
                        break
                    }
                }
                if (!appEntry)
                    continue
                secs = Number(appEntry.seconds) || 0
            }
            if (cat) {
                secs = 0
                var by = appEntry ? appEntry.by_category : item.by_category
                if (by && by.length) {
                    for (var j = 0; j < by.length; ++j) {
                        if (Sunburst.matchesFilter(by[j].id, cat))
                            secs += Number(by[j].seconds) || 0
                    }
                } else if (!root.appFilter
                        && Sunburst.matchesFilter(item.category, cat)) {
                    secs = Number(item.seconds) || 0
                }
            }
            if (secs > 0) {
                out.push({
                    app: display,
                    seconds: secs,
                    category: cat,
                    label: meta ? meta.label : String(item.label || ""),
                    color: cat ? meta.color
                        : root.colorFor(item.color, Commons.Color.accent),
                    isOther: false
                })
            }
        }
        out.sort(function (a, b) {
            return (b.seconds || 0) - (a.seconds || 0)
                || String(a.app).localeCompare(String(b.app))
        })
        return out
    }
    readonly property bool dataVisible: !!root.report && root.report.available === true
    readonly property bool setupRunning: !!root.service && root.service.setupRunning
    readonly property bool setupFailed: !!root.service
        && root.service.setupState === "failed"
    readonly property string setupErrorText: {
        if (!root.service)
            return ""
        var e = String(root.service.setupError || "")
        var s = String(root.service.error || "")
        return e.length > 0 ? e : s
    }
    readonly property bool setupVisible: !root.report
        && (root.setupRunning || !root.service || root.setupFailed
            || !!root.service.error)
    readonly property bool loadingVisible: !!root.service && !root.report
        && !root.service.error && !root.setupRunning && !root.setupFailed
    readonly property bool noDataVisible: !!root.report
        && root.report.available !== true

    function fmtNum(v) {
        return I18n.formatNumber(Number(v) || 0)
    }

    function fmtDuration(sec) {
        return Format.duration(sec, root.fmtNum)
    }

    function formatValue(value) {
        if (root.activeUnit === "count")
            return root.fmtNum(Number(value) || 0)
        return root.fmtDuration(value)
    }

    function sourceWatcherName(source) {
        var src = source || {}
        return String(src.watcher || src.label || src.id || "")
    }

    function sourceLabel(source) {
        var src = source || {}
        var id = String(src.id || "")
        switch (id) {
        case "focus": return strings.t("sources.label.focus")
        case "web": return strings.t("sources.label.web")
        case "editor": return strings.t("sources.label.editor")
        case "input": return strings.t("sources.label.input")
        case "media": return strings.t("sources.label.media")
        case "anki": return strings.t("sources.label.anki")
        }
        return String(src.label || id)
    }

    function viewLabel(value) {
        if (root.currentSource) {
            var labels = root.currentSource.view_labels || {}
            var key = labels[value]
            if (key)
                return strings.t(String(key))
        }
        if (value === "categories")
            return strings.t("panel.categories")
        return String(value || "")
    }

    function sourceUnitLabel(source) {
        var src = source || {}
        var id = String(src.id || "")
        switch (id) {
        case "web": return strings.t("sources.unit.web")
        case "editor": return strings.t("sources.unit.editor")
        case "input": return strings.t("sources.unit.input")
        case "media": return strings.t("sources.unit.media")
        case "anki": return strings.t("sources.unit.anki")
        }
        return String(src.unit_label || "")
    }

    function findSource(id) {
        if (!id || id === "focus")
            return null
        for (var i = 0; i < root.sources.length; ++i) {
            if (String(root.sources[i].id || "") === String(id))
                return root.sources[i]
        }
        return null
    }

    function selectSource(id) {
        id = String(id || "focus")
        if (root.activeSourceId === id)
            return
        root.activeSourceId = id
        root.sourceView = ""
        root.sourceTopField = ""
        root.categoryFilter = ""
        root.appFilter = ""
        root.appFilterColor = ""
        root.refreshInsights()
    }

    function resolveViewMode() {
        var opts = root.activeViews || []
        var preferred = root.currentSource ? root.sourceView : root.baseView
        for (var i = 0; i < opts.length; ++i)
            if (String(opts[i].value) === preferred)
                return preferred
        return opts.length > 0 ? String(opts[0].value) : ""
    }

    function dimensionItems(key) {
        if (root.currentSource) {
            var tops = root.currentSource.stats
                && root.currentSource.stats.tops
                ? root.currentSource.stats.tops : {}
            return tops[key] || []
        }
        return root.baseTopItems(root.stats, key)
    }

    function dimensionNormalizedItems(key) {
        var raw = root.dimensionItems(key)
        var out = []
        for (var i = 0; i < raw.length; ++i)
            out.push(root.normalizeEntry(raw[i]))
        return out
    }

    function resolveTopField() {
        var dims = root.activeDimensions || []
        var preferred = root.currentSource
            ? root.sourceTopField : root.baseTopField
        for (var i = 0; i < dims.length; ++i)
            if (String(dims[i].key) === preferred)
                return preferred
        var fallback = dims.length > 0 ? String(dims[0].key) : ""
        for (var j = 0; j < dims.length; ++j) {
            var key = String(dims[j].key)
            if (root.dimensionItems(key).length > 1)
                return key
        }
        return fallback
    }

    function setViewMode(value) {
        var next = String(value || "")
        if (!next)
            return
        if (root.currentSource)
            root.sourceView = next
        else
            root.baseView = next
        if (next !== "categories")
            root.categoryFilter = ""
    }

    function setTopField(value) {
        var next = String(value || "")
        if (!next)
            return
        root.appFilter = ""
        root.appFilterColor = ""
        if (root.currentSource)
            root.sourceTopField = next
        else
            root.baseTopField = next
    }

    function hasTopOption(key) {
        var opts = root.topOptions || []
        for (var i = 0; i < opts.length; ++i)
            if (String(opts[i].value) === key)
                return true
        return false
    }

    readonly property bool rowClickable: root.topField === "app"
        && root.currentSource === null && root.hasTopOption("title")

    function filterTitlesByApp(app, color) {
        var name = String(app || "")
        if (!name || !root.rowClickable)
            return
        root.appFilter = name
        root.appFilterColor = root.colorFor(color, Commons.Color.accent)
        if (root.currentSource)
            root.sourceTopField = "title"
        else
            root.baseTopField = "title"
    }

    function clearAppFilter() {
        if (!root.appFilter)
            return
        root.appFilter = ""
        root.appFilterColor = ""
        if (root.topField === "title") {
            if (root.currentSource)
                root.sourceTopField = "app"
            else
                root.baseTopField = "app"
        }
    }

    function fieldLabel(key, fallback) {
        switch (String(key || "")) {
        case "app": return strings.t("fields.app")
        case "title": return strings.t("fields.title")
        case "url": return strings.t("fields.url")
        case "audible": return strings.t("fields.audible")
        case "incognito": return strings.t("fields.incognito")
        case "domain": return strings.t("fields.domain")
        case "project": return strings.t("fields.project")
        case "file": return strings.t("fields.file")
        case "language": return strings.t("fields.language")
        case "branch": return strings.t("fields.branch")
        case "keys": return strings.t("fields.keys")
        case "clicks": return strings.t("fields.clicks")
        case "player": return strings.t("fields.player")
        case "artist": return strings.t("fields.artist")
        case "album": return strings.t("fields.album")
        case "deck": return strings.t("fields.deck")
        case "cards": return strings.t("fields.cards")
        case "ease": return strings.t("fields.ease")
        }
        return String(fallback || key || "")
    }

    function baseDimensions() {
        var labels = {}
        for (var s = 0; s < root.sources.length; ++s) {
            var src = root.sources[s] || {}
            if (String(src.id || "") !== "focus")
                continue
            var dims = src.dimensions || []
            for (var d = 0; d < dims.length; ++d) {
                if (dims[d] && dims[d].key)
                    labels[String(dims[d].key)]
                        = String(dims[d].label || dims[d].key)
            }
        }
        var stats = root.stats
        var keys = ["app", "title"]
        if (stats && stats.domains && stats.domains.length > 0)
            keys.push("domain")
        if (stats && stats.projects && stats.projects.length > 0)
            keys.push("project")
        var out = []
        for (var i = 0; i < keys.length; ++i) {
            var key = keys[i]
            var items = root.baseTopItems(stats, key)
            if (items && items.length > 0) {
                out.push({
                    key: key,
                    label: root.fieldLabel(key, labels[key] || key)
                })
            }
        }
        return out
    }

    function sourceDimensions(source) {
        var dims = source && source.dimensions ? source.dimensions : []
        var tops = source && source.stats && source.stats.tops
            ? source.stats.tops : {}
        var out = []
        for (var i = 0; i < dims.length; ++i) {
            var dim = dims[i] || {}
            var key = String(dim.key || "")
            if (!key)
                continue
            var items = tops[key]
            if (items && items.length > 0) {
                out.push({
                    key: key,
                    label: root.fieldLabel(key, dim.label || key)
                })
            }
        }
        return out
    }

    function normalizeEntry(item) {
        var src = item || {}
        var by = []
        var rawBy = src.by_category || []
        for (var i = 0; i < rawBy.length; ++i) {
            var b = rawBy[i] || {}
            by.push({
                id: String(b.id || ""),
                label: String(b.label || ""),
                color: String(b.color || ""),
                seconds: Number(b.value !== undefined
                    ? b.value : b.seconds) || 0
            })
        }
        var byApp = []
        var rawByApp = src.by_app || []
        for (var a = 0; a < rawByApp.length; ++a) {
            var entry = rawByApp[a] || {}
            var entryBy = []
            var rawEntryBy = entry.by_category || []
            for (var b = 0; b < rawEntryBy.length; ++b) {
                var eb = rawEntryBy[b] || {}
                entryBy.push({
                    id: String(eb.id || ""),
                    seconds: Number(eb.value !== undefined
                        ? eb.value : eb.seconds) || 0
                })
            }
            byApp.push({
                app: String(entry.app || ""),
                seconds: Number(entry.value !== undefined
                    ? entry.value : entry.seconds) || 0,
                by_category: entryBy
            })
        }
        return {
            app: String(src.app || src.title || src.label || ""),
            title: String(src.title || ""),
            seconds: Number(src.value !== undefined
                ? src.value : src.seconds) || 0,
            category: String(src.category || ""),
            label: String(src.label || ""),
            color: String(src.color || ""),
            by_category: by,
            by_app: byApp
        }
    }

    function baseTopItems(stats, key) {
        if (!stats)
            return []
        if (key === "title")
            return stats.titles || []
        if (key === "domain")
            return stats.domains || []
        if (key === "project")
            return stats.projects || []
        return stats.apps || []
    }

    function baseEntries(stats) {
        var raw = root.baseTopItems(stats, root.topField)
        var out = []
        for (var i = 0; i < raw.length; ++i)
            out.push(root.normalizeEntry(raw[i]))
        return out
    }

    function sourceEntries(source) {
        var tops = source && source.stats && source.stats.tops
            ? source.stats.tops : {}
        var items = tops[root.topField] || []
        var out = []
        for (var i = 0; i < items.length; ++i)
            out.push(root.normalizeEntry(items[i]))
        return out
    }

    function sourceCategories(source) {
        var breakdown = source && source.stats
            ? source.stats.breakdown || [] : []
        var out = []
        for (var i = 0; i < breakdown.length; ++i) {
            var item = breakdown[i] || {}
            var value = Number(item.value !== undefined
                ? item.value : item.seconds) || 0
            if (value <= 0)
                continue
            out.push({
                id: String(item.id || ""),
                label: String(item.label || item.id || ""),
                color: String(item.color || ""),
                seconds: value
            })
        }
        return out
    }

    function chartBarValue(bar) {
        if (!bar)
            return 0
        return Number(bar.value !== undefined ? bar.value : bar.seconds) || 0
    }

    function productivityText(value) {
        var v = Number(value) || 0
        var rounded = Math.round(v * 10) / 10
        var text = Math.abs(rounded).toFixed(1)
        if (rounded > 0) return "+" + text
        if (rounded < 0) return "-" + text
        return "0.0"
    }

    function dayShort(dateStr) {
        return Format.dayShort(dateStr, Qt.locale(I18n.formatLocale))
    }

    function formatLocalDateTime(ms) {
        var d = new Date(Number(ms) || 0)
        if (isNaN(d.getTime()))
            return ""
        function pad(v) { return (v < 10 ? "0" : "") + v }
        var dateStr = d.getFullYear() + "-" + pad(d.getMonth() + 1)
            + "-" + pad(d.getDate())
        var label = Format.dateLabel(dateStr,
            Qt.locale(I18n.formatLocale), true)
        var time = pad(d.getHours()) + ":" + pad(d.getMinutes())
        return label ? label + " · " + time : time
    }

    function chartPeriodLabel() {
        if (root.activeChartMode === "plan") {
            if (!root.planSelected)
                return strings.t("panel.plan")
            var name = Format.safeText(root.planSelected.name || "", 200)
            var started = Number(root.planSelected.started_ms || 0)
            if (!(started > 0))
                return name
            var when = root.formatLocalDateTime(started)
            return when ? name + " · " + when : name
        }
        var c = root.chart
        if (!c)
            return ""
        if (root.chartView === "week")
            return strings.t("panel.weekNumber")
                .arg(root.fmtNum(c.week_number || 0))
                .arg(String(c.anchor || "").slice(0, 4))
        var locale = Qt.locale(I18n.formatLocale)
        if (root.chartView === "month")
            return Format.monthLabel(c.anchor, locale)
        return Format.dateLabel(c.anchor, locale, true)
    }

    function chartCanShift(delta) {
        if (root.activeChartMode === "plan") {
            var key = delta < 0 ? root.planPrevKey : root.planNextKey
            return key !== ""
        }
        return true
    }

    function shiftChart(delta) {
        if (!root.service)
            return
        if (root.activeChartMode === "plan") {
            var key = delta < 0 ? root.planPrevKey : root.planNextKey
            if (key !== "")
                root.service.planSelectKey(key)
            return
        }
        root.service.shiftPeriod(delta)
    }

    function showChartBarLabel(bar, index) {
        if (root.chartView === "day")
            return index % 3 === 0
        if (root.chartView === "week")
            return true
        if (root.chartView === "month") {
            var d = Format.dayOfMonth(bar.date)
            return d === 1 || d % 5 === 0 || bar.is_current === true
        }
        return false
    }

    function chartBarLabel(bar, index) {
        if (root.chartView === "day")
            return Format.hourShort(index)
        if (root.chartView === "week")
            return root.dayShort(bar.date)
        if (root.chartView === "month")
            return String(Format.dayOfMonth(bar.date))
        return ""
    }

    function chartBarOpacity(bar) {
        if (bar.is_future === true)
            return 0.16
        return root.chartBarValue(bar) > 0 ? 0.52 : 0.22
    }

    function isChartBarSelected(index) {
        if (root.planChartMode) {
            var block = root.planSelectedBlocks[index]
            return block ? root.isPlanBlockSelected(block) : false
        }
        var bar = root.chartBars[index]
        return bar ? root.isBarSelected(bar, index) : false
    }

    function chartSegmentOpacity(seg, barIndex, segIndex) {
        var bar = root.chartActiveBars[barIndex]
        if (!bar || !seg)
            return 0
        if (!root.planChartMode && bar.is_future === true)
            return 0.16
        var hovered = chartArea.hoveredIndex === barIndex
            ? chartArea.hoveredSegment : -1
        if (hovered >= 0)
            return segIndex === hovered ? 1 : 0.42
        var selected = root.isChartBarSelected(barIndex)
        var active = root.activeCategory
        if (active.length > 0) {
            if (!Chart.matchesFilter(seg.id, active))
                return 0.20
            return selected ? 1 : 0.85
        }
        return selected ? 1
            : (chartArea.hoveredIndex === barIndex ? 0.82 : 0.68)
    }

    function planBlockRange(block) {
        if (!block)
            return null
        var start = Number(block.started_ms || 0)
        var end = block.ended_ms
            ? Number(block.ended_ms)
            : Number(root.report && root.report.now_ms || 0)
        if (start <= 0 || end <= start)
            return null
        return { start: start, end: end }
    }

    function isPlanBlockSelected(block) {
        if (!root.service)
            return false
        var range = root.planBlockRange(block)
        if (!range || root.service.selectionStartMs < 0)
            return false
        if (block.ended_ms)
            return root.service.selectionStartMs === range.start
                && root.service.selectionEndMs === range.end
        return root.service.selectionStartMs === range.start
    }

    function planPlannedHeight(index) {
        var block = root.planSelectedBlocks[index]
        if (!block || root.planChartMax <= 0)
            return 0
        return Math.min(root.chartPlotHeight,
            root.chartPlotHeight * (Number(block.planned_seconds) || 0)
                / root.planChartMax)
    }

    function planBlockTooltipText(block) {
        if (!block)
            return ""
        var name = Format.safeText(block.name || "", 80)
        var planned = root.fmtDuration(Number(block.planned_seconds) || 0)
        if (root.planSelected && root.planSelected.is_scheduled === true
                && String(block.status || "") === "pending") {
            return name + "\n" + strings.t("plan.planned").arg(planned)
        }
        var actual = root.fmtDuration(Number(block.actual_seconds) || 0)
        return name + "\n"
            + strings.t("plan.plannedActual").arg(planned).arg(actual)
    }

    function planSegmentTooltipText(block, index, segmentIndex) {
        var stack = root.planStacks[index]
        var seg = stack && stack.segments
            ? stack.segments[segmentIndex] : null
        if (!block || !seg)
            return root.planBlockTooltipText(block)
        var focused = Number(block.focused_seconds) || 0
        if (focused <= 0)
            focused = Number(block.actual_seconds) || 0
        var pct = focused > 0
            ? Math.round(seg.seconds / focused * 100) : 0
        var lines = [Format.safeText(block.name || "", 80)]
        lines.push(strings.t("plan.plannedActual")
            .arg(root.fmtDuration(Number(block.planned_seconds) || 0))
            .arg(root.fmtDuration(Number(block.actual_seconds) || 0)))
        lines.push(Format.safeText(seg.label || seg.id, 40))
        lines.push(root.formatValue(seg.seconds) + " · "
            + root.fmtNum(pct) + "%")
        return lines.join("\n")
    }

    function togglePlanChartSelection(index, segmentIndex) {
        if (!root.service || index < 0
                || index >= root.planSelectedBlocks.length)
            return
        var block = root.planSelectedBlocks[index]
        var range = root.planBlockRange(block)
        if (!range)
            return
        var rangeMatches = root.service.selectionStartMs === range.start
            && (block.ended_ms
                ? root.service.selectionEndMs === range.end
                : root.service.selectionStartMs === range.start)
        var stack = root.planStacks[index]
        var seg = segmentIndex >= 0 && stack && stack.segments
            ? stack.segments[segmentIndex] : null
        if (!seg) {
            if (rangeMatches && String(root.categoryFilter || "") === "") {
                root.clearChartSelection()
                return
            }
            root.categoryFilter = ""
            root.service.selectRange(range.start, range.end)
            return
        }
        var cat = String(seg.id || "")
        if (rangeMatches && String(root.categoryFilter || "") === cat) {
            root.clearChartSelection()
            return
        }
        root.categoryFilter = cat
        root.service.selectRange(range.start, range.end)
    }
    function insightContext() {
        return root.selection
            ? strings.t("insights.selected") : strings.t("insights.today")
    }

    function categoryLabelFor(cat) {
        return String(cat && (cat.label || cat.id) || "")
            .replace(/>/g, " › ")
    }

    function formatDayValue(dateStr) {
        var day = root.dayShort(dateStr)
        var dom = Format.dayOfMonth(dateStr)
        if (day && dom > 0)
            return day + " " + root.fmtNum(dom)
        return String(dateStr || "")
    }

    function buildInsightPool() {
        var out = []
        var stats = root.stats
        if (!stats)
            return out
        function add(key, title, value, caption, color) {
            if (value === null || value === undefined || String(value).length === 0)
                return
            out.push({
                key: key,
                title: String(title),
                value: String(value),
                caption: String(caption || ""),
                valueColor: color || ""
            })
        }
        if (root.currentSource) {
            var sourceTotal = Math.max(0, Number(stats.total !== undefined
                ? stats.total : stats.total_seconds) || 0)
            var sourceContext = root.insightContext()
            if (sourceTotal > 0)
                add("srcTotal", strings.t("sources.total"),
                    root.formatValue(sourceTotal), sourceContext)
            var dims = root.activeDimensions || []
            for (var di = 0; di < dims.length; ++di) {
                var dim = dims[di] || {}
                var dkey = String(dim.key || "")
                var items = root.dimensionNormalizedItems(dkey)
                if (items.length === 0)
                    continue
                var top = items[0]
                var topPct = sourceTotal > 0
                    ? Math.round(Number(top.seconds) / sourceTotal * 100)
                    : 0
                add("srcDim:" + dkey, String(dim.label || dkey),
                    Format.safeText(top.app || "", 20),
                    root.formatValue(top.seconds) + " · "
                        + root.fmtNum(topPct) + "%")
            }
            var metrics = stats.metrics || []
            for (var mi = 0; mi < metrics.length; ++mi) {
                var metric = metrics[mi] || {}
                if (!metric.key)
                    continue
                var mval = metric.mode === "avg"
                    ? Number(metric.value || 0).toFixed(1)
                    : root.fmtNum(Number(metric.value) || 0)
                add("srcMetric:" + String(metric.key),
                    root.fieldLabel(metric.key, metric.label),
                    mval,
                    metric.mode === "avg"
                        ? strings.t("sources.metricAverage")
                        : strings.t("sources.metricTotal"))
            }
            if (stats.peak_hour !== null
                    && stats.peak_hour !== undefined) {
                var peakVal = stats.hours
                    ? Number(stats.hours[stats.peak_hour]) || 0 : 0
                add("srcPeak", strings.t("insights.peakHour"),
                    Format.hourLabel(stats.peak_hour),
                    sourceTotal > 0 ? root.formatValue(peakVal)
                        : sourceContext)
            }
            var sourceBreakdown = root.categories || []
            if (sourceBreakdown.length > 0) {
                var topArc = root.sunburstParents.length > 0
                    ? root.sunburstParents[0] : sourceBreakdown[0]
                var topValue = Number(topArc.seconds) || 0
                var topPct = sourceTotal > 0
                    ? Math.round(topValue / sourceTotal * 100) : 0
                add("srcBreakdown", root.viewLabel("categories"),
                    Format.safeText(root.categoryLabelFor(topArc), 20),
                    root.formatValue(topValue) + " · "
                        + root.fmtNum(topPct) + "%")
            }
            var sourceEntries = root.entries || []
            if (sourceEntries.length > 1)
                add("srcDistinct", strings.t("sources.distinct"),
                    root.fmtNum(sourceEntries.length), sourceContext)
            return out
        }
        var context = root.insightContext()
        var total = Math.max(0, Number(stats.total_seconds) || 0)
        var longest = Math.max(0,
            Number(stats.longest_session_seconds) || 0)
        if (longest > 0)
            add("longest", strings.t("insights.longest"),
                root.fmtDuration(longest),
                stats.longest_session_app
                    ? Format.safeText(stats.longest_session_app, 22)
                    : context)
        if (total > 0)
            add("switches", strings.t("insights.switches"),
                root.fmtNum(stats.switches || 0), context)
        if (stats.peak_hour !== null && stats.peak_hour !== undefined)
            add("peakHour", strings.t("insights.peakHour"),
                Format.hourLabel(stats.peak_hour), context)

        var app = stats.apps && stats.apps.length > 0 ? stats.apps[0] : null
        if (app && Number(app.seconds) > 0) {
            var appPct = total > 0
                ? Math.round(Number(app.seconds) / total * 100) : 0
            add("topApp", strings.t("insights.topApp"),
                Format.safeText(app.app || "", 20),
                root.fmtDuration(app.seconds) + " · "
                    + root.fmtNum(appPct) + "%")
        }
        var cat = stats.categories && stats.categories.length > 0
            ? stats.categories[0] : null
        if (cat && Number(cat.seconds) > 0) {
            var catPct = total > 0
                ? Math.round(Number(cat.seconds) / total * 100) : 0
            add("topCategory", strings.t("insights.topCategory"),
                Format.safeText(root.categoryLabelFor(cat), 20),
                root.fmtDuration(cat.seconds) + " · "
                    + root.fmtNum(catPct) + "%")
        }
        var ttl = stats.titles && stats.titles.length > 0
            ? stats.titles[0] : null
        if (ttl && Number(ttl.seconds) > 0
                && String(ttl.title || "").length > 0) {
            var ttlPct = total > 0
                ? Math.round(Number(ttl.seconds) / total * 100) : 0
            add("topTitle", strings.t("insights.topTitle"),
                Format.safeText(ttl.title, 20),
                root.fmtDuration(ttl.seconds) + " · "
                    + root.fmtNum(ttlPct) + "%")
        }
        var afk = Math.max(0, Number(stats.afk_seconds) || 0)
        if (afk > 0) {
            var tracked = total + afk
            var afkPct = tracked > 0
                ? Math.round(afk / tracked * 100) : 0
            add("away", strings.t("insights.away"),
                root.fmtDuration(afk),
                strings.t("insights.awayCaption").arg(root.fmtNum(afkPct)))
        }

        var report = root.report
        var todayStats = report && report.today ? report.today : null
        var week = report && report.week ? report.week : null
        var days = week && week.days ? week.days : []
        if (todayStats && days.length >= 2) {
            var yday = null
            for (var i = days.length - 1; i >= 0; --i) {
                if (String(days[i].date) < String(report.date)) {
                    yday = days[i]
                    break
                }
            }
            if (!yday)
                yday = days[days.length - 2]
            if (yday) {
                var todaySecs = Number(todayStats.total_seconds) || 0
                var ySecs = Number(yday.total_seconds) || 0
                if (todaySecs > 0 || ySecs > 0) {
                    var delta = todaySecs - ySecs
                    var diff = delta === 0 ? "0m"
                        : (delta > 0 ? "+" : "-")
                            + root.fmtDuration(Math.abs(delta))
                    var diffColor = delta > 0 ? "#9ece6a"
                        : (delta < 0 ? "#f7768e" : "")
                    add("vsYesterday",
                        strings.t("insights.vsYesterday"), diff,
                        strings.t("insights.vsYesterdayCaption")
                            .arg(root.fmtDuration(todaySecs))
                            .arg(root.fmtDuration(ySecs)),
                        diffColor)
                }
            }
        }
        if (week && Number(week.total_seconds) > 0) {
            add("last7", strings.t("insights.last7Days"),
                root.fmtDuration(week.total_seconds),
                strings.t("insights.avgPerDay")
                    .arg(root.fmtDuration(week.avg_seconds)))
            var active = 0
            var best = null
            for (var j = 0; j < days.length; ++j) {
                var day = days[j]
                var secs = Number(day.total_seconds) || 0
                if (secs > 0)
                    active++
                if (secs > 0 && (!best
                        || secs > (Number(best.total_seconds) || 0)))
                    best = day
            }
            if (active > 0)
                add("activeDays", strings.t("insights.activeDays"),
                    root.fmtNum(active) + " / "
                        + root.fmtNum(days.length),
                    strings.t("insights.last7Days"))
            if (best)
                add("busiestDay", strings.t("insights.busiestDay"),
                    root.formatDayValue(best.date),
                    root.fmtDuration(best.total_seconds))
        }
        return out
    }

    function refreshInsights() {
        var pool = root.buildInsightPool()
        root.insightPool = pool
        var pages = Insights.pageCount(pool, root.insightPageSize)
        if (pages === 0) {
            root.insightPage = 0
            root.insightCards = []
            return
        }
        if (root.insightPage >= pages)
            root.insightPage = 0
        root.insightCards = Insights.page(pool, root.insightPage,
            root.insightPageSize)
    }

    function shiftInsightPage(delta) {
        var pages = Insights.pageCount(root.insightPool, root.insightPageSize)
        if (pages <= 1)
            return
        root.insightPage = Insights.shift(root.insightPage, delta, pages)
        root.insightCards = Insights.page(root.insightPool, root.insightPage,
            root.insightPageSize)
        if (root.popupOpen)
            insightTimer.restart()
    }

    function sunburstTooltipText(arc) {
        if (!arc)
            return ""
        var pct = root.statsTotal > 0
            ? Math.round(arc.seconds / root.statsTotal * 100) : 0
        return Format.safeText(arc.label, 48) + "\n"
            + root.formatValue(arc.seconds) + " · "
            + root.fmtNum(pct) + "%"
    }

    function chartBarPeriodText(bar, index) {
        if (root.chartView === "day")
            return Format.hourShort(index) + ":00 – "
                + Format.hourShort((index + 1) % 24) + ":00"
        return Format.dateLabel(bar ? bar.date : "",
            Qt.locale(I18n.formatLocale))
    }

    function chartTooltipText(bar, index) {
        if (!bar)
            return ""
        var label = root.chartBarPeriodText(bar, index)
        var amount = root.chartBarValue(bar)
        var value
        if (amount <= 0 && bar.is_future === true)
            value = strings.t("chart.future")
        else if (amount <= 0)
            value = strings.t("chart.noActivity")
        else
            value = root.formatValue(amount)
        return label + "\n" + value
    }

    function chartSegmentTooltipText(bar, index, segmentIndex) {
        var stack = root.chartStacks[index]
        var seg = stack && stack.segments
            ? stack.segments[segmentIndex] : null
        if (!seg)
            return root.chartTooltipText(bar, index)
        var total = root.chartBarValue(bar)
        var pct = total > 0 ? Math.round(seg.seconds / total * 100) : 0
        var lines = [root.chartBarPeriodText(bar, index)]
        lines.push(Format.safeText(seg.label || seg.id, 40))
        lines.push(root.formatValue(seg.seconds) + " · "
            + root.fmtNum(pct) + "%")
        return lines.join("\n")
    }

    function parseLocalDay(dateStr) {
        var parts = String(dateStr || "").split("-")
        if (parts.length !== 3)
            return null
        var d = new Date(Number(parts[0]), Number(parts[1]) - 1,
            Number(parts[2]))
        return isNaN(d.getTime()) ? null : d
    }

    function barStartMs(bar, index) {
        var d = root.parseLocalDay(bar ? bar.date : "")
        if (!d)
            return -1
        if (root.chartView === "day")
            d.setHours(index, 0, 0, 0)
        else
            d.setHours(0, 0, 0, 0)
        return d.getTime()
    }

    function barEndMs(bar, index) {
        if (root.chartView === "day")
            return root.barStartMs(bar, index) + 3600000
        var d = root.parseLocalDay(bar ? bar.date : "")
        if (!d)
            return -1
        d.setHours(0, 0, 0, 0)
        d.setDate(d.getDate() + 1)
        return d.getTime()
    }

    function isBarSelected(bar, index) {
        if (!root.service || root.service.selectionStartMs < 0)
            return false
        return root.barStartMs(bar, index) === root.service.selectionStartMs
            && root.barEndMs(bar, index) === root.service.selectionEndMs
    }

    function clearChartSelection() {
        if (!root.service)
            return
        root.categoryFilter = ""
        root.service.clearSelection()
    }

    function toggleChartSelection(index, segmentIndex) {
        if (!root.service || index < 0 || index >= root.chartBars.length)
            return
        var bar = root.chartBars[index]
        var s = root.barStartMs(bar, index)
        var e = root.barEndMs(bar, index)
        if (s < 0 || e <= s)
            return
        var rangeMatches = root.service.selectionStartMs === s
            && root.service.selectionEndMs === e
        var stack = root.chartStacks[index]
        var seg = segmentIndex >= 0 && stack && stack.segments
            ? stack.segments[segmentIndex] : null
        if (!seg) {
            if (rangeMatches && String(root.categoryFilter || "") === "") {
                root.clearChartSelection()
                return
            }
            root.categoryFilter = ""
            root.service.selectRange(s, e)
            return
        }
        var cat = String(seg.id || "")
        if (rangeMatches && String(root.categoryFilter || "") === cat) {
            root.clearChartSelection()
            return
        }
        root.categoryFilter = cat
        root.service.selectRange(s, e)
    }

    function colorFor(hex, fallback) {
        return Format.validColor(hex) ? hex : fallback
    }

    function categoryMeta(id) {
        var arc = Sunburst.find(root.sunburstModel, id)
        if (arc) {
            return {
                label: String(arc.label || id),
                color: root.colorFor(arc.color, Commons.Color.accent)
            }
        }
        return { label: String(id || ""), color: Commons.Color.accent }
    }

    function sunburstGeometry(w, h) {
        var outerR = Math.min(w, h) / 2 - 1
        var childInnerR = outerR - root.ringOuterThickness
        var parentOuterR = childInnerR - root.ringGap
        var parentInnerR = parentOuterR - root.ringInnerThickness
        return {
            outerR: outerR,
            childInnerR: childInnerR,
            parentOuterR: parentOuterR,
            parentInnerR: parentInnerR
        }
    }

    function sunburstArcAt(mx, my, w, h) {
        var model = root.sunburstModel
        if (!model || !model.parents || model.parents.length === 0)
            return null
        var dx = mx - w / 2
        var dy = my - h / 2
        var dist = Math.sqrt(dx * dx + dy * dy)
        var g = root.sunburstGeometry(w, h)
        var kind = ""
        if (dist >= g.parentInnerR && dist <= g.parentOuterR)
            kind = "parent"
        else if (dist >= g.childInnerR && dist <= g.outerR)
            kind = "child"
        else
            return null
        var ang = Math.atan2(dy, dx) + Math.PI / 2
        if (ang < 0)
            ang += Math.PI * 2
        return Sunburst.arcAt(model, ang / (Math.PI * 2), kind)
    }

    function toggleCategoryFilter(id) {
        if (!id)
            return
        root.categoryFilter = root.activeCategory === id ? "" : id
    }

    function pluginDir() {
        var url = String(Qt.resolvedUrl("."))
        if (url.indexOf("file://") === 0) url = url.slice(7)
        if (url.length > 1 && url.charAt(url.length - 1) === "/")
            url = url.slice(0, -1)
        return url
    }

    function installCommand() {
        var dir = root.pluginDir()
        if (!dir || dir.charAt(0) !== "/")
            dir = "~/.config/omarchy/plugins/felixzsh.focustime"
        return dir + "/install.sh"
    }

    readonly property string label: {
        if (!root.report)
            return root.service
                && (root.service.loading || root.setupRunning) ? "…" : "—"
        return root.fmtDuration(root.todayTotal)
    }

    readonly property string tooltipText: {
        if (!root.service && !root.report)
            return strings.t("tooltip.unavailable")
        if (root.setupRunning)
            return strings.t("tooltip.setup")
        if (root.service && (root.service.error || root.setupFailed)
                && !root.report)
            return strings.t("tooltip.error")
        if (root.planActive) {
            var lines = [Format.safeText(
                root.planActive.name || "", 120)]
            if (root.planBlock) {
                var blockName = Format.safeText(
                    root.planBlock.name || "", 200)
                if (blockName)
                    lines.push(blockName)
            }
            lines.push(root.planBarTotalText)
            return lines.join("\n")
        }
        return strings.t("tooltip.today")
            .arg(root.fmtDuration(root.todayTotal))
    }

    component SectionTitle: Text {
        textFormat: Text.PlainText
        color: root.dimText
        font.family: Style.font.family
        font.pixelSize: Style.font.caption
        font.bold: true
    }

    component StatCard: Rectangle {
        id: card
        property string title: ""
        property string value: ""
        property string caption: ""
        property color valueColor: root.textColor
        Layout.fillWidth: true
        implicitHeight: cardColumn.implicitHeight + Style.space(12)
        radius: Style.space(6)
        color: Util.alpha(Commons.Color.popups.text, 0.05)

        Column {
            id: cardColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: Style.space(8)
            anchors.rightMargin: Style.space(8)
            spacing: 1

            Text {
                width: parent.width
                textFormat: Text.PlainText
                text: card.title
                color: root.dimText
                font.family: Style.font.family
                font.pixelSize: Style.font.caption
                elide: Text.ElideRight
            }
            Text {
                width: parent.width
                textFormat: Text.PlainText
                text: card.value
                color: card.valueColor
                font.family: Style.font.family
                font.pixelSize: Style.font.body
                font.bold: true
                elide: Text.ElideRight
            }
            Text {
                width: parent.width
                textFormat: Text.PlainText
                text: card.caption
                color: root.dimText
                font.family: Style.font.family
                font.pixelSize: Style.font.caption
                elide: Text.ElideRight
            }
        }
    }

    component SegmentButton: Rectangle {
        id: seg
        property string label
        property bool selected: false
        property bool enabled: true
        signal activated()

        opacity: seg.enabled ? 1 : 0.4
        implicitWidth: segText.implicitWidth + Style.space(14)
        implicitHeight: segText.implicitHeight + Style.space(8)
        radius: Style.space(4)
        color: seg.selected
            ? Util.alpha(Commons.Color.accent, 0.28)
            : root.trackColor
        border.width: seg.selected ? 1 : 0
        border.color: Util.alpha(Commons.Color.accent, 0.55)

        Text {
            id: segText
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: seg.label
            color: seg.selected ? root.textColor : root.dimText
            font.family: Style.font.family
            font.pixelSize: Style.font.bodySmall
            font.bold: seg.selected
        }
        MouseArea {
            anchors.fill: parent
            enabled: seg.enabled
            cursorShape: seg.enabled
                ? Qt.PointingHandCursor : Qt.ArrowCursor
            onClicked: if (seg.enabled) seg.activated()
        }
    }

    component MarqueeText: Item {
        id: mq
        property string text: ""
        property color color: root.textColor
        property bool animate: true
        property real gap: Style.space(28)
        property real speed: 36
        readonly property real contentWidth: mqText1.implicitWidth
        readonly property bool scrolling: mq.animate && mq.width > 0
            && mq.contentWidth > mq.width + 1
        property real scrollX: 0
        implicitWidth: mqText1.implicitWidth
        implicitHeight: mqText1.implicitHeight
        clip: true

        onTextChanged: {
            mq.scrollX = 0
            if (mq.scrolling)
                mqAnim.restart()
        }

        Row {
            id: mqRow
            x: mq.scrolling
                ? mq.scrollX
                : Math.max(0, (mq.width - mq.contentWidth) / 2)
            y: Math.max(0, (mq.height - height) / 2)
            spacing: mq.gap

            Text {
                id: mqText1
                textFormat: Text.PlainText
                text: mq.text
                color: mq.color
                font.family: Style.font.family
                font.pixelSize: Style.font.body
                font.bold: true
                renderType: Text.NativeRendering
            }
            Text {
                visible: mq.scrolling
                textFormat: Text.PlainText
                text: mq.text
                color: mq.color
                font.family: Style.font.family
                font.pixelSize: Style.font.body
                font.bold: true
                renderType: Text.NativeRendering
            }
        }

        SequentialAnimation {
            id: mqAnim
            running: mq.scrolling
            loops: Animation.Infinite
            onRunningChanged: if (!running) mq.scrollX = 0
            PauseAnimation { duration: 1600 }
            NumberAnimation {
                target: mq
                property: "scrollX"
                from: 0
                to: -(mq.contentWidth + mq.gap)
                duration: Math.max(2600,
                    (mq.contentWidth + mq.gap) / mq.speed * 1000)
                easing.type: Easing.Linear
            }
        }
    }

    component NavButton: Rectangle {
        id: nav
        property string glyph: "‹"
        property bool enabled: true
        signal activated()

        opacity: nav.enabled ? 1 : 0.35
        implicitWidth: Style.space(22)
        implicitHeight: Style.space(22)
        radius: Style.space(4)
        color: nav.enabled
                && (navArea.containsMouse || navArea.pressed)
            ? root.trackColor : "transparent"

        Text {
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: nav.glyph
            color: root.textColor
            font.family: Style.font.family
            font.pixelSize: Style.font.subtitle
        }

        Timer {
            id: repeatDelay
            interval: 320
            repeat: false
            onTriggered: if (nav.enabled) repeatTimer.start()
        }
        Timer {
            id: repeatTimer
            interval: 110
            repeat: true
            onTriggered: if (nav.enabled) nav.activated()
        }

        MouseArea {
            id: navArea
            anchors.fill: parent
            enabled: nav.enabled
            hoverEnabled: true
            cursorShape: nav.enabled
                ? Qt.PointingHandCursor : Qt.ArrowCursor
            onPressed: {
                if (!nav.enabled)
                    return
                nav.activated()
                repeatTimer.stop()
                repeatDelay.restart()
            }
            onReleased: {
                repeatDelay.stop()
                repeatTimer.stop()
            }
            onCanceled: {
                repeatDelay.stop()
                repeatTimer.stop()
            }
        }
    }

    TextMetrics {
        id: planGlyphMetrics
        font.family: root.bar && root.bar.fontFamily
            ? root.bar.fontFamily : Style.font.family
        font.pixelSize: Style.font.body
        text: root.glyph
    }
    TextMetrics {
        id: planTitleMetrics
        font.family: root.bar && root.bar.fontFamily
            ? root.bar.fontFamily : Style.font.family
        font.pixelSize: Style.font.body
        text: root.showPlanBar ? root.planBarPlanText : ""
    }
    TextMetrics {
        id: planBlockMetrics
        font.family: root.bar && root.bar.fontFamily
            ? root.bar.fontFamily : Style.font.family
        font.pixelSize: Style.font.body
        text: root.showPlanBar ? root.planBarBlockText : ""
    }
    TextMetrics {
        id: planTotalMetrics
        font.family: root.bar && root.bar.fontFamily
            ? root.bar.fontFamily : Style.font.family
        font.pixelSize: Style.font.body
        text: root.showPlanBar ? root.planBarTotalText : ""
    }

    Timer {
        id: planBarClockTimer
        interval: 1000
        repeat: true
        running: !!root.planActive
        onTriggered: root.clockMs = Date.now()
    }

    Timer {
        id: planBarSwapTimer
        interval: 12000
        repeat: true
        running: root.planBarAlternates
        onTriggered: planBarSwapAnim.restart()
    }

    SequentialAnimation {
        id: planBarSwapAnim
        NumberAnimation {
            target: planBarTextItem
            property: "opacity"
            to: 0
            duration: 220
            easing.type: Easing.InOutQuad
        }
        ScriptAction {
            script: root.planBarIndex = (root.planBarIndex + 1)
                % Math.max(1, root.planBarItems.length)
        }
        NumberAnimation {
            target: planBarTextItem
            property: "opacity"
            to: 1
            duration: 260
            easing.type: Easing.InOutQuad
        }
    }

    implicitWidth: button.implicitWidth
    implicitHeight: button.implicitHeight

    WidgetButton {
        id: button
        anchors.fill: parent
        bar: root.bar
        labelVisible: !root.showPlanBar
        hasVisualContent: true
        text: root.showPlanBar ? "" : (root.iconOnly
            ? root.glyph
            : root.glyph + " " + root.label)
        fixedWidth: root.showPlanBar ? root.planBarWidth : -1
        tooltipText: root.tooltipText

        Item {
            id: planBar
            visible: root.showPlanBar
            anchors.fill: parent
            anchors.leftMargin: button.scaledHorizontalMargin
            anchors.rightMargin: button.scaledHorizontalMargin

            Text {
                id: planBarGlyph
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                textFormat: Text.PlainText
                text: root.glyph
                color: button.foreground
                font.family: button.fontFamily
                font.pixelSize: button.fontSize
                renderType: Text.NativeRendering
            }

            Item {
                id: planBarClip
                anchors.left: planBarGlyph.right
                anchors.leftMargin: Style.space(6)
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                clip: true

                Text {
                    id: planBarTextItem
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    textFormat: Text.PlainText
                    text: root.planBarText
                    color: root.planBarUrgent
                        ? Commons.Color.urgent : button.foreground
                    font.family: button.fontFamily
                    font.pixelSize: button.fontSize
                    renderType: Text.NativeRendering
                    elide: Text.ElideRight
                    opacity: 1
                }
            }
        }

        onPressed: function (b) {
            if (b === Qt.RightButton) {
                root.syncSetting("iconOnly", !root.iconOnly)
            } else {
                root.popupOpen = !root.popupOpen
            }
        }
    }

    KeyboardPanel {
        id: popup
        anchorItem: root
        bar: root.bar
        owner: root
        open: root.popupOpen
        contentWidth: popup.fittedContentWidth(Style.space(420))
        contentHeight: popup.fittedContentHeight(content.implicitHeight)

        Column {
            id: content
            width: parent.width
            spacing: Style.space(12)

            // ---- Setup / error -----------------------------------------
            Column {
                visible: root.setupVisible
                width: parent.width
                spacing: Style.space(8)

                Text {
                    width: parent.width
                    textFormat: Text.PlainText
                    text: strings.t(root.setupRunning
                        ? "panel.setupProgressTitle" : "panel.setupTitle")
                    color: root.textColor
                    font.family: Style.font.family
                    font.pixelSize: Style.font.subtitle
                    font.bold: true
                }
                Text {
                    width: parent.width
                    textFormat: Text.PlainText
                    text: root.setupRunning
                        ? strings.t("panel.setupProgressHint")
                        : (root.setupFailed
                            ? strings.t("panel.setupFailedHint")
                            : strings.t("panel.setupHint"))
                    color: root.dimText
                    font.family: Style.font.family
                    font.pixelSize: Style.font.bodySmall
                    wrapMode: Text.Wrap
                }
                Rectangle {
                    visible: !root.setupRunning
                    width: parent.width
                    height: setupCmd.implicitHeight + Style.space(12)
                    radius: Style.space(5)
                    color: root.trackColor
                    Text {
                        id: setupCmd
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: Style.space(8)
                        anchors.rightMargin: Style.space(8)
                        textFormat: Text.PlainText
                        text: root.installCommand()
                        color: root.textColor
                        font.family: Style.font.family
                        font.pixelSize: Style.font.bodySmall
                        wrapMode: Text.WrapAnywhere
                    }
                }
                Text {
                    visible: root.setupErrorText.length > 0
                    width: parent.width
                    textFormat: Text.PlainText
                    text: Format.safeText(root.setupErrorText, 260)
                    color: Commons.Color.urgent
                    font.family: Style.font.family
                    font.pixelSize: Style.font.caption
                    wrapMode: Text.Wrap
                }
                Row {
                    visible: root.setupFailed
                    spacing: Style.space(8)
                    SegmentButton {
                        label: strings.t("panel.setupRetry")
                        selected: true
                        onActivated: if (root.service) root.service.retrySetup()
                    }
                }
            }

            // ---- Loading / no data -------------------------------------
            Text {
                visible: root.loadingVisible
                width: parent.width
                textFormat: Text.PlainText
                text: strings.t("panel.loading")
                color: root.dimText
                font.family: Style.font.family
                font.pixelSize: Style.font.body
            }

            Column {
                visible: root.noDataVisible
                width: parent.width
                spacing: Style.space(4)
                Text {
                    width: parent.width
                    textFormat: Text.PlainText
                    text: strings.t("panel.noData")
                    color: root.textColor
                    font.family: Style.font.family
                    font.pixelSize: Style.font.subtitle
                    font.bold: true
                }
                Text {
                    width: parent.width
                    textFormat: Text.PlainText
                    text: strings.t("panel.noDataHint")
                    color: root.dimText
                    font.family: Style.font.family
                    font.pixelSize: Style.font.bodySmall
                    wrapMode: Text.Wrap
                }
            }

            // ---- Filters + bars ----------------------------------------
            Column {
                visible: root.dataVisible
                    && (root.chartBars.length > 0 || root.planChartMode)
                width: parent.width
                spacing: Style.space(6)

                RowLayout {
                    width: parent.width
                    spacing: Style.space(6)

                    Row {
                        spacing: 2
                        SegmentButton {
                            label: strings.t("panel.plan")
                            selected: root.activeChartMode === "plan"
                            enabled: root.planDayHasPlan
                            onActivated: if (root.service && root.planDayHasPlan)
                                root.service.setView("plan")
                        }
                        SegmentButton {
                            label: strings.t("panel.day")
                            selected: root.activeChartMode === "day"
                            onActivated: if (root.service) root.service.setView("day")
                        }
                        SegmentButton {
                            label: strings.t("panel.week")
                            selected: root.activeChartMode === "week"
                            onActivated: if (root.service) root.service.setView("week")
                        }
                        SegmentButton {
                            label: strings.t("panel.month")
                            selected: root.activeChartMode === "month"
                            onActivated: if (root.service) root.service.setView("month")
                        }
                    }
                    Item { Layout.fillWidth: true }
                    RowLayout {
                        spacing: Style.space(2)
                        NavButton {
                            glyph: "‹"
                            enabled: root.chartCanShift(-1)
                            onActivated: root.shiftChart(-1)
                        }
                        MarqueeText {
                            text: root.chartPeriodLabel()
                            animate: root.activeChartMode === "plan"
                            Layout.alignment: Qt.AlignVCenter
                            Layout.preferredWidth: root.activeChartMode
                                    === "plan"
                                ? Style.space(160) : Style.space(124)
                        }
                        NavButton {
                            glyph: "›"
                            enabled: root.chartCanShift(1)
                            onActivated: root.shiftChart(1)
                        }
                    }
                }

                RowLayout {
                    visible: root.sources.length > 1
                    width: parent.width
                    spacing: Style.space(6)

                    SectionTitle {
                        Layout.alignment: Qt.AlignVCenter
                        text: strings.t("panel.source")
                    }
                    Dropdown {
                        id: sourceDropdown
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignVCenter
                        height: Style.space(24)
                        rowHeight: Style.space(24)
                        showLabel: false
                        label: ""
                        value: root.activeSourceId
                        options: root.sourceOptions
                        foreground: root.textColor
                        background: Commons.Color.popups.background
                        fontFamily: Style.font.family
                        onChanged: function(value) {
                            root.selectSource(value)
                        }
                    }
                }

                Item {
                    id: chartWrapper
                    width: parent.width
                    height: chartArea.height

                    Item {
                        id: chartArea
                        width: root.showPlanNext
                            ? chartWrapper.width - planChartNext.width
                                - Style.space(8)
                            : chartWrapper.width
                        height: chartRow.height

                        readonly property int barCount:
                            root.chartActiveBars
                                ? root.chartActiveBars.length : 0
                        readonly property real barWidth: barCount > 0
                            ? Math.max(1,
                                (width - (barCount - 1)
                                    * root.chartActiveSpacing)
                                    / barCount)
                            : 0
                        readonly property real slot: barCount > 0
                            ? (width + root.chartActiveSpacing) / barCount
                            : 1
                        readonly property int hoveredIndex:
                            chartMouse.containsMouse
                                && width > 0 && barCount > 0
                            ? Math.max(0, Math.min(barCount - 1,
                                Math.floor(chartMouse.mouseX / slot)))
                            : -1
                        readonly property var hoveredBar: hoveredIndex >= 0
                            ? root.chartActiveBars[hoveredIndex] : null
                        readonly property int hoveredSegment: {
                            if (hoveredIndex < 0 || !chartMouse.containsMouse)
                                return -1
                            var stack = root.chartActiveStacks[hoveredIndex]
                            if (!stack || !stack.segments)
                                return -1
                            var barX = hoveredIndex * (barWidth
                                + root.chartActiveSpacing)
                            return Chart.hit(stack.segments,
                                chartMouse.mouseX - barX, chartMouse.mouseY,
                                barWidth)
                        }
                        readonly property var hoveredSegmentData:
                            hoveredIndex >= 0 && hoveredSegment >= 0
                                ? (root.chartActiveStacks[hoveredIndex]
                                    && root.chartActiveStacks[hoveredIndex]
                                        .segments
                                    ? root.chartActiveStacks[hoveredIndex]
                                        .segments[hoveredSegment] : null)
                                : null
                        readonly property int selectedIndex: {
                            if (!root.service
                                    || root.service.selectionStartMs < 0)
                                return -1
                            for (var i = 0; i < barCount; ++i)
                                if (root.isChartBarSelected(i))
                                    return i
                            return -1
                        }

                        Rectangle {
                            visible: chartArea.selectedIndex >= 0
                            x: chartArea.selectedIndex * (chartArea.barWidth
                                + root.chartActiveSpacing) - 1
                            y: -Style.space(2)
                            width: chartArea.barWidth + 2
                            height: chartArea.height + Style.space(4)
                            radius: Style.space(3)
                            color: Util.alpha(Commons.Color.accent, 0.16)
                            border.width: 1
                            border.color: Util.alpha(Commons.Color.accent, 0.65)
                        }

                        Rectangle {
                            visible: chartArea.hoveredIndex >= 0
                                && chartArea.hoveredSegment < 0
                            x: chartArea.hoveredIndex * (chartArea.barWidth
                                + root.chartActiveSpacing) - 1
                            y: -Style.space(2)
                            width: chartArea.barWidth + 2
                            height: chartArea.height + Style.space(4)
                            radius: Style.space(2)
                            color: Util.alpha(Commons.Color.popups.text, 0.10)
                        }

                        Row {
                            id: chartRow
                            width: parent.width
                            spacing: root.chartActiveSpacing

                            Repeater {
                                model: root.chartActiveBars
                                Column {
                                    id: chartBarColumn
                                    property int barIndex: index
                                    width: chartArea.barWidth
                                    spacing: Style.space(3)

                                    Item {
                                        id: chartBarPlot
                                        width: parent.width
                                        height: root.chartPlotHeight
                                        readonly property int barIndex:
                                            parent.barIndex
                                        readonly property var stack:
                                            root.chartActiveStacks[barIndex]
                                                || { segments: [],
                                                    height: 0 }

                                        Rectangle {
                                            visible: !root.planChartMode
                                                && chartBarPlot.stack.height <= 0
                                            anchors.bottom: parent.bottom
                                            width: parent.width
                                            height: Style.space(2)
                                            radius: Math.min(Style.space(2),
                                                width / 2)
                                            color: Commons.Color.accent
                                            opacity: root.isChartBarSelected(
                                                    chartBarPlot.barIndex)
                                                ? 1.0
                                                : root.chartBarOpacity(
                                                    modelData)
                                        }

                                        Repeater {
                                            model: chartBarPlot.stack.segments
                                            Rectangle {
                                                x: 0
                                                y: modelData.y
                                                width: chartBarPlot.width
                                                height: modelData.height
                                                radius: 0
                                                color: modelData.color
                                                opacity:
                                                    root.chartSegmentOpacity(
                                                        modelData,
                                                        chartBarPlot.barIndex,
                                                        index)
                                            }
                                        }

                                        Rectangle {
                                            visible: root.planChartMode
                                            anchors.bottom: parent.bottom
                                            width: parent.width
                                            height: root.planPlannedHeight(
                                                chartBarPlot.barIndex)
                                            radius: 0
                                            color: chartBarPlot.stack.height
                                                    <= 0
                                                ? Util.alpha(root.textColor,
                                                    0.05) : "transparent"
                                            border.width: 1
                                            border.color: Util.alpha(
                                                root.textColor, 0.18)
                                        }

                                        Rectangle {
                                            visible: root.planChartMode
                                            z: 2
                                            x: -Style.space(1)
                                            width: parent.width
                                                + Style.space(2)
                                            height: Math.max(1,
                                                Style.space(1))
                                            y: root.chartPlotHeight
                                                - root.planPlannedHeight(
                                                    chartBarPlot.barIndex)
                                                - height / 2
                                            radius: 0
                                            color: root.textColor
                                            opacity: 0.9
                                        }
                                    }
                                    Text {
                                        visible: root.planChartMode
                                            || root.showChartBarLabel(
                                                modelData,
                                                chartBarColumn.barIndex)
                                        width: parent.width
                                        horizontalAlignment: Text.AlignHCenter
                                        textFormat: Text.PlainText
                                        text: root.planChartMode
                                            ? Format.safeText(modelData
                                                ? (modelData.name || "")
                                                : "", 24)
                                            : root.chartBarLabel(modelData,
                                                chartBarColumn.barIndex)
                                        elide: root.planChartMode
                                            ? Text.ElideRight : Text.ElideNone
                                        color: root.isChartBarSelected(
                                                chartBarColumn.barIndex)
                                            ? root.textColor : root.dimText
                                        font.family: Style.font.family
                                        font.pixelSize: root.planChartMode
                                            ? Style.font.caption
                                            : (root.chartView === "month"
                                                ? Math.max(8,
                                                    Style.font.caption - 1)
                                                : Style.font.caption)
                                        font.bold: root.isChartBarSelected(
                                            chartBarColumn.barIndex)
                                    }
                                }
                            }
                        }

                        Rectangle {
                            visible: chartArea.hoveredSegmentData !== null
                            x: chartArea.hoveredIndex * (chartArea.barWidth
                                + root.chartActiveSpacing)
                            y: chartArea.hoveredSegmentData
                                ? chartArea.hoveredSegmentData.y : 0
                            width: chartArea.barWidth
                            height: chartArea.hoveredSegmentData
                                ? chartArea.hoveredSegmentData.height : 0
                            color: Util.alpha(root.textColor, 0.16)
                            border.width: 1
                            border.color: Util.alpha(root.textColor, 0.40)
                        }

                        Canvas {
                            id: nowLine
                            visible: !root.planChartMode
                                && root.chartCurrentIndex >= 0
                            x: root.chartCurrentIndex * (chartArea.barWidth
                                + root.chartActiveSpacing)
                                + chartArea.barWidth / 2 - width / 2
                            y: -Style.space(2)
                            width: 1
                            height: root.chartPlotHeight + Style.space(4)
                            opacity: 0.42
                            onPaint: {
                                var ctx = getContext("2d")
                                ctx.clearRect(0, 0, width, height)
                                ctx.strokeStyle = root.textColor
                                ctx.lineWidth = 1
                                ctx.setLineDash([3, 3])
                                ctx.beginPath()
                                ctx.moveTo(0.5, 0)
                                ctx.lineTo(0.5, height)
                                ctx.stroke()
                            }
                            Connections {
                                target: root
                                function onTextColorChanged() {
                                    nowLine.requestPaint()
                                }
                            }
                            onHeightChanged: requestPaint()
                        }

                        MouseArea {
                            id: chartMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: root.service
                                ? Qt.PointingHandCursor : Qt.ArrowCursor
                            onClicked: {
                                if (root.planChartMode)
                                    root.togglePlanChartSelection(
                                        chartArea.hoveredIndex,
                                        chartArea.hoveredSegment)
                                else
                                    root.toggleChartSelection(
                                        chartArea.hoveredIndex,
                                        chartArea.hoveredSegment)
                            }
                        }

                        PanelToolTip {
                            visible: chartArea.hoveredBar !== null
                            delay: 0
                            fontFamily: Style.font.family
                            x: Math.max(0, Math.min(chartArea.width - width,
                                (chartArea.hoveredIndex + 0.5) * chartArea.slot
                                    - width / 2))
                            y: -height - Style.space(6)
                            text: chartArea.hoveredBar
                                ? (root.planChartMode
                                    ? (chartArea.hoveredSegment >= 0
                                        ? root.planSegmentTooltipText(
                                            chartArea.hoveredBar,
                                            chartArea.hoveredIndex,
                                            chartArea.hoveredSegment)
                                        : root.planBlockTooltipText(
                                            chartArea.hoveredBar))
                                    : (chartArea.hoveredSegment >= 0
                                        ? root.chartSegmentTooltipText(
                                            chartArea.hoveredBar,
                                            chartArea.hoveredIndex,
                                            chartArea.hoveredSegment)
                                        : root.chartTooltipText(
                                            chartArea.hoveredBar,
                                            chartArea.hoveredIndex)))
                                : ""
                        }
                    }

                    SegmentButton {
                        id: planChartNext
                        visible: root.showPlanNext
                        anchors.right: parent.right
                        y: Math.max(0, (root.chartPlotHeight - height) / 2)
                        label: root.service && root.service.planBusy
                            ? "…" : strings.t("panel.planNext")
                        selected: true
                        onActivated: if (root.service)
                            root.service.planNext()
                    }
                }

            }

            // ---- Categories ring + Top apps ---------------------------
            Column {
                visible: root.dataVisible
                width: parent.width
                spacing: Style.space(6)

                Text {
                    visible: root.statsTotal <= 0
                    width: parent.width
                    textFormat: Text.PlainText
                    text: strings.t("panel.empty")
                    color: root.dimText
                    font.family: Style.font.family
                    font.pixelSize: Style.font.bodySmall
                }

                Item {
                    id: vizRow
                    visible: (root.statsTotal > 0 || root.planChartMode)
                        && (root.activeViews.length > 0
                            || root.topOptions.length > 0)
                    width: parent.width
                    readonly property real gap: Style.space(12)
                    readonly property real columnWidth: (width - gap) / 2
                    height: titlesRow.height + Style.space(6) + root.ringSize

                    Item {
                        id: titlesRow
                        width: parent.width
                        height: Math.max(viewDropdown.height,
                            topDropdown.height, Style.space(24))
                        TextMetrics {
                            id: appTagMetrics
                            font.family: Style.font.family
                            font.pixelSize: Style.font.caption
                            text: Format.safeText(root.appFilter, 18)
                        }

                        Dropdown {
                            id: viewDropdown
                            visible: root.activeViews.length > 0
                            x: 0
                            anchors.verticalCenter: parent.verticalCenter
                            width: Math.min(vizRow.columnWidth,
                                Style.space(112))
                            height: Style.space(24)
                            rowHeight: Style.space(24)
                            showLabel: false
                            label: ""
                            value: root.viewMode
                            options: root.activeViews
                            foreground: root.textColor
                            background: Commons.Color.popups.background
                            fontFamily: Style.font.family
                            onChanged: function(value) {
                                root.setViewMode(value)
                                viewDropdown.value = Qt.binding(function() {
                                    return root.viewMode
                                })
                            }
                        }
                        Item {
                            x: vizRow.width - vizRow.columnWidth
                            anchors.verticalCenter: parent.verticalCenter
                            width: vizRow.columnWidth
                            height: Style.space(24)
                            readonly property real tagMaxWidth: Math.max(
                                Style.space(40), width - topDropdown.width
                                    - Style.space(4))

                            Dropdown {
                                id: topDropdown
                                visible: root.topOptions.length > 0
                                anchors.left: parent.left
                                anchors.verticalCenter: parent.verticalCenter
                                width: Math.min(parent.width,
                                    Style.space(80))
                                height: Style.space(24)
                                rowHeight: Style.space(24)
                                showLabel: false
                                label: ""
                                value: root.topField
                                options: root.topOptions
                                foreground: root.textColor
                                background: Commons.Color.popups.background
                                fontFamily: Style.font.family
                                onChanged: function(value) {
                                    root.setTopField(value)
                                    // Dropdown assigns its own value on
                                    // select; restore the binding.
                                    topDropdown.value = Qt.binding(function() {
                                        return root.topField
                                    })
                                }
                            }

                            Rectangle {
                                id: appFilterTag
                                visible: root.appFilter.length > 0
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                height: Style.space(24)
                                width: Math.min(parent.tagMaxWidth,
                                    appTagMetrics.advanceWidth
                                        + Style.space(24))
                                radius: Style.space(4)
                                color: Util.alpha(
                                    root.appFilterColor, 0.20)
                                border.width: 1
                                border.color: Util.alpha(
                                    root.appFilterColor, 0.55)

                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: Style.space(6)
                                    anchors.rightMargin: Style.space(4)
                                    spacing: Style.space(2)

                                    Text {
                                        Layout.fillWidth: true
                                        textFormat: Text.PlainText
                                        text: Format.safeText(
                                            root.appFilter, 18)
                                        color: root.textColor
                                        font.family: Style.font.family
                                        font.pixelSize: Style.font.caption
                                        elide: Text.ElideRight
                                    }
                                    Text {
                                        textFormat: Text.PlainText
                                        text: "×"
                                        color: root.textColor
                                        font.family: Style.font.family
                                        font.pixelSize: Style.font.caption
                                        font.bold: true
                                        MouseArea {
                                            anchors.fill: parent
                                            anchors.margins: -Style.space(4)
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: root.clearAppFilter()
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Item {
                        id: sunburstSlot
                        visible: root.viewMode === "categories"
                            && root.sunburstVisible
                        x: 0
                        y: titlesRow.height + Style.space(6)
                        width: vizRow.columnWidth
                        height: root.ringSize

                        Item {
                            id: sunburstItem
                            anchors.centerIn: parent
                            width: root.ringSize
                            height: root.ringSize

                            Canvas {
                                id: sunburstCanvas
                                anchors.fill: parent
                                property var model: root.sunburstModel
                                property string hoveredKind: sunburstMouse.hoveredArc
                                    ? String(sunburstMouse.hoveredArc.kind) : ""
                                property string hoveredId: sunburstMouse.hoveredArc
                                    ? String(sunburstMouse.hoveredArc.id) : ""
                                property string hoveredParentId:
                                    sunburstMouse.hoveredArc
                                        ? String(sunburstMouse.hoveredArc.parentId)
                                        : ""
                                property string selectedId: root.activeCategory
                                property color track: root.trackColor
                                onModelChanged: {
                                    if (sunburstMouse)
                                        sunburstMouse.hoveredArc = null
                                    requestPaint()
                                }
                                onHoveredKindChanged: requestPaint()
                                onHoveredIdChanged: requestPaint()
                                onHoveredParentIdChanged: requestPaint()
                                onSelectedIdChanged: requestPaint()
                                onTrackChanged: requestPaint()
                                onWidthChanged: requestPaint()
                                onHeightChanged: requestPaint()
                                onPaint: {
                                    var ctx = getContext("2d")
                                    ctx.clearRect(0, 0, width, height)
                                    var parents = model && model.parents
                                        ? model.parents : []
                                    if (parents.length === 0) {
                                        ctx.globalAlpha = 1.0
                                        return
                                    }
                                    var cx = width / 2
                                    var cy = height / 2
                                    var g = root.sunburstGeometry(width, height)
                                    var tau = Math.PI * 2
                                    function trackBand(r0, r1) {
                                        if (r1 <= r0) return
                                        ctx.beginPath()
                                        ctx.arc(cx, cy, (r0 + r1) / 2,
                                            0, tau)
                                        ctx.lineWidth = r1 - r0
                                        ctx.strokeStyle = track
                                        ctx.stroke()
                                    }
                                    trackBand(g.parentInnerR, g.parentOuterR)
                                    trackBand(g.childInnerR, g.outerR)
                                    var focusKind = hoveredKind
                                    var focusId = hoveredId
                                    var focusParentId = hoveredParentId
                                    var selKind = ""
                                    var selParentId = ""
                                    if (selectedId.length > 0) {
                                        for (var s = 0;
                                                s < parents.length; ++s) {
                                            var sp = parents[s]
                                            if (sp.id === selectedId) {
                                                selKind = "parent"
                                                selParentId = sp.id
                                                break
                                            }
                                            var sk = sp.children || []
                                            for (var skm = 0;
                                                    skm < sk.length; ++skm) {
                                                if (sk[skm].id
                                                        === selectedId) {
                                                    selKind = "child"
                                                    selParentId = sp.id
                                                    break
                                                }
                                            }
                                            if (selKind.length > 0)
                                                break
                                        }
                                    }
                                    if (focusKind.length === 0) {
                                        focusKind = selKind
                                        focusId = selectedId
                                        focusParentId = selParentId
                                    }
                                    function alphaFor(kind, id, parentId) {
                                        if (focusKind.length === 0)
                                            return kind === "child" ? 0.68 : 1.0
                                        if (focusKind === "parent") {
                                            return (kind === "parent"
                                                ? id === focusId
                                                : parentId === focusId)
                                                ? 1.0 : 0.24
                                        }
                                        if (focusKind === "child") {
                                            return (kind === "parent"
                                                ? id === focusParentId
                                                : id === focusId)
                                                ? 1.0 : 0.24
                                        }
                                        return 1.0
                                    }
                                    var parentGap = parents.length > 1
                                        ? 0.025 : 0
                                    var i
                                    for (i = 0; i < parents.length; ++i) {
                                        var p = parents[i]
                                        var pa0 = p.startFrac * tau
                                            - Math.PI / 2 + parentGap / 2
                                        var pa1 = p.endFrac * tau
                                            - Math.PI / 2 - parentGap / 2
                                        if (pa1 <= pa0)
                                            continue
                                        ctx.beginPath()
                                        ctx.arc(cx, cy, g.parentOuterR,
                                            pa0, pa1, false)
                                        ctx.arc(cx, cy, g.parentInnerR,
                                            pa1, pa0, true)
                                        ctx.closePath()
                                        ctx.globalAlpha = alphaFor("parent",
                                            p.id, p.id)
                                        ctx.fillStyle = p.color
                                        ctx.fill()
                                    }
                                    for (i = 0; i < parents.length; ++i) {
                                        var kids = parents[i].children || []
                                        var childGap = kids.length > 1
                                            ? 0.018 : 0
                                        for (var j = 0;
                                                j < kids.length; ++j) {
                                            var c = kids[j]
                                            var ca0 = c.startFrac * tau
                                                - Math.PI / 2 + childGap / 2
                                            var ca1 = c.endFrac * tau
                                                - Math.PI / 2 - childGap / 2
                                            if (ca1 <= ca0)
                                                continue
                                            ctx.beginPath()
                                            ctx.arc(cx, cy, g.outerR,
                                                ca0, ca1, false)
                                            ctx.arc(cx, cy, g.childInnerR,
                                                ca1, ca0, true)
                                            ctx.closePath()
                                            ctx.globalAlpha = alphaFor(
                                                "child", c.id, c.parentId)
                                            ctx.fillStyle = c.color
                                            ctx.fill()
                                        }
                                    }
                                    if (selKind.length > 0) {
                                        ctx.globalAlpha = 0.9
                                        ctx.lineWidth = 1.5
                                        ctx.strokeStyle = root.textColor
                                        for (i = 0;
                                                i < parents.length; ++i) {
                                            var op = parents[i]
                                            if (selKind === "parent"
                                                    && op.id
                                                        === selectedId) {
                                                var oa0 = op.startFrac * tau
                                                    - Math.PI / 2
                                                    + parentGap / 2
                                                var oa1 = op.endFrac * tau
                                                    - Math.PI / 2
                                                    - parentGap / 2
                                                ctx.beginPath()
                                                ctx.arc(cx, cy,
                                                    g.parentOuterR,
                                                    oa0, oa1, false)
                                                ctx.arc(cx, cy,
                                                    g.parentInnerR,
                                                    oa1, oa0, true)
                                                ctx.closePath()
                                                ctx.stroke()
                                            }
                                            var ok = op.children || []
                                            var ogap = ok.length > 1
                                                ? 0.018 : 0
                                            for (var oi = 0;
                                                    oi < ok.length; ++oi) {
                                                var oc = ok[oi]
                                                if (selKind !== "child"
                                                        || oc.id
                                                            !== selectedId)
                                                    continue
                                                var oca0 = oc.startFrac
                                                    * tau - Math.PI / 2
                                                    + ogap / 2
                                                var oca1 = oc.endFrac
                                                    * tau - Math.PI / 2
                                                    - ogap / 2
                                                ctx.beginPath()
                                                ctx.arc(cx, cy, g.outerR,
                                                    oca0, oca1, false)
                                                ctx.arc(cx, cy,
                                                    g.childInnerR,
                                                    oca1, oca0, true)
                                                ctx.closePath()
                                                ctx.stroke()
                                            }
                                        }
                                    }
                                    ctx.globalAlpha = 1.0
                                }
                            }

                            Item {
                                id: centerBox
                                z: 2
                                anchors.centerIn: sunburstCanvas
                                width: Math.max(totalText.implicitWidth,
                                    root.currentSource ? subText.implicitWidth
                                        : scoreBox.width)
                                height: totalText.implicitHeight + 1
                                    + (root.currentSource
                                        ? (subText.visible
                                            ? subText.implicitHeight : 0)
                                        : scoreBox.height)

                                Text {
                                    id: totalText
                                    anchors.top: parent.top
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    textFormat: Text.PlainText
                                    text: root.formatValue(root.statsTotal)
                                    color: root.textColor
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.body
                                    font.bold: true
                                }

                                Text {
                                    id: subText
                                    anchors.top: totalText.bottom
                                    anchors.topMargin: 1
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    visible: root.currentSource !== null
                                        && root.activeUnitLabel.length > 0
                                    textFormat: Text.PlainText
                                    text: root.activeUnitLabel
                                    color: root.dimText
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.caption
                                    font.bold: true
                                }

                                Item {
                                    id: scoreBox
                                    visible: root.currentSource === null
                                    anchors.top: totalText.bottom
                                    anchors.topMargin: 1
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    width: scoreText.implicitWidth
                                    height: scoreText.implicitHeight

                                    Text {
                                        id: scoreText
                                        anchors.fill: parent
                                        textFormat: Text.PlainText
                                        text: root.productivityText(
                                            root.productivityScore)
                                        color: root.productivityScore > 0
                                            ? "#9ece6a"
                                            : (root.productivityScore < 0
                                                ? "#f7768e" : root.dimText)
                                        font.family: Style.font.family
                                        font.pixelSize: Style.font.caption
                                        font.bold: true
                                    }
                                    MouseArea {
                                        id: scoreMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                    }
                                    PanelToolTip {
                                        visible: scoreMouse.containsMouse
                                        delay: 250
                                        fontFamily: Style.font.family
                                        x: (scoreBox.width - width) / 2
                                        y: scoreBox.height + Style.space(4)
                                        text: visible
                                            ? strings.t(
                                                "insights.productivityScore")
                                            : ""
                                    }
                                }
                            }

                            MouseArea {
                                id: sunburstMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                property var hoveredArc: null

                                function updateHover(mx, my) {
                                    var arc = root.sunburstArcAt(mx, my,
                                        width, height)
                                    if (!arc) {
                                        if (hoveredArc !== null)
                                            hoveredArc = null
                                        return
                                    }
                                    if (hoveredArc
                                            && hoveredArc.kind === arc.kind
                                            && hoveredArc.id === arc.id)
                                        return
                                    hoveredArc = arc
                                }

                                onPositionChanged: function (mouse) {
                                    updateHover(mouse.x, mouse.y)
                                }
                                onClicked: function (mouse) {
                                    var arc = root.sunburstArcAt(mouse.x,
                                        mouse.y, width, height)
                                    if (arc)
                                        root.toggleCategoryFilter(arc.id)
                                }
                                onExited: hoveredArc = null
                            }

                            PanelToolTip {
                                visible: sunburstMouse.hoveredArc !== null
                                delay: 0
                                fontFamily: Style.font.family
                                x: Math.max(0, Math.min(sunburstItem.width - width,
                                    sunburstItem.width / 2 - width / 2))
                                y: -height - Style.space(6)
                                text: visible
                                    ? root.sunburstTooltipText(
                                        sunburstMouse.hoveredArc)
                                    : ""
                            }
                        }
                    }

                    ListView {
                        id: appsList
                        visible: root.topOptions.length > 0
                        x: sunburstSlot.width + vizRow.gap
                        y: titlesRow.height + Style.space(6)
                        width: vizRow.columnWidth
                        height: root.ringSize
                        clip: true
                        spacing: Style.space(4)
                        model: root.appList
                        boundsBehavior: Flickable.StopAtBounds

                        ScrollBar.vertical: ScrollBar {
                            policy: ScrollBar.AsNeeded
                            width: Style.space(4)
                            contentItem: Rectangle {
                                implicitWidth: Style.space(3)
                                radius: width / 2
                                color: Util.alpha(Commons.Color.popups.text, 0.35)
                            }
                            background: Item {}
                        }

                        delegate: Item {
                            id: appRow
                            width: appsList.width - Style.space(6)
                            height: Style.space(26)
                            readonly property bool clickable: root.rowClickable
                                && !modelData.isOther

                            Rectangle {
                                anchors.fill: parent
                                radius: Style.space(4)
                                color: rowMouse.containsMouse && appRow.clickable
                                    ? Util.alpha(Commons.Color.accent, 0.16)
                                    : root.trackColor
                            }
                            Rectangle {
                                anchors.left: parent.left
                                anchors.top: parent.top
                                anchors.bottom: parent.bottom
                                width: root.appRowMax > 0
                                    ? Math.min(parent.width,
                                        Math.max(Style.space(4),
                                            parent.width
                                                * (Number(modelData.seconds) || 0)
                                                / root.appRowMax))
                                    : 0
                                radius: Style.space(4)
                                color: Util.alpha(
                                    modelData.isOther ? root.dimText
                                        : root.colorFor(modelData.color,
                                            Commons.Color.accent),
                                    0.24)
                            }
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: Style.space(7)
                                anchors.rightMargin: Style.space(7)
                                spacing: Style.space(6)

                                Rectangle {
                                    width: Style.space(7)
                                    height: width
                                    radius: width / 2
                                    color: modelData.isOther ? root.dimText
                                        : root.colorFor(modelData.color,
                                            Commons.Color.accent)
                                }
                                Text {
                                    Layout.fillWidth: true
                                    textFormat: Text.PlainText
                                    text: Format.safeText(modelData.app, 30)
                                    color: modelData.isOther
                                        ? root.dimText : root.textColor
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.bodySmall
                                    font.bold: !modelData.isOther
                                    elide: Text.ElideRight
                                }
                                Text {
                                    textFormat: Text.PlainText
                                    text: root.formatValue(modelData.seconds)
                                    color: root.dimText
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.caption
                                }
                            }

                            Rectangle {
                                anchors.fill: parent
                                radius: Style.space(4)
                                color: "transparent"
                                border.width: rowMouse.containsMouse
                                    && appRow.clickable ? 1 : 0
                                border.color: Util.alpha(
                                    Commons.Color.accent, 0.55)
                            }
                            MouseArea {
                                id: rowMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                acceptedButtons: Qt.LeftButton
                                cursorShape: appRow.clickable
                                    ? Qt.PointingHandCursor : Qt.ArrowCursor
                                onClicked: if (appRow.clickable)
                                    root.filterTitlesByApp(modelData.app,
                                        modelData.color)
                            }
                            TextMetrics {
                                id: rowTitleMetrics
                                font.family: Style.font.family
                                font.pixelSize: Style.font.bodySmall
                                text: String(modelData.app || "")
                            }
                            PanelToolTip {
                                id: rowTooltip
                                visible: rowMouse.containsMouse
                                    && String(modelData.app || "").length > 0
                                delay: 300
                                width: Math.min(Style.space(320),
                                    Math.max(Style.space(90),
                                        rowTitleMetrics.advanceWidth
                                            + Style.space(24)))
                                x: parent.width - width
                                y: -height - Style.space(4)
                                text: String(modelData.app || "")
                            }
                        }
                    }

                }
            }

            // ---- Insights ----------------------------------------------
            RowLayout {
                visible: root.dataVisible && root.insightCards.length > 0
                width: parent.width
                spacing: Style.space(4)

                NavButton {
                    visible: root.insightPageCount > 1
                    glyph: "‹"
                    Layout.alignment: Qt.AlignVCenter
                    onActivated: root.shiftInsightPage(-1)
                }
                Repeater {
                    model: root.insightCards
                    StatCard {
                        title: modelData.title || ""
                        value: modelData.value || ""
                        caption: modelData.caption || ""
                        valueColor: modelData.valueColor
                            && String(modelData.valueColor).length > 0
                            ? modelData.valueColor : root.textColor
                    }
                }
                NavButton {
                    visible: root.insightPageCount > 1
                    glyph: "›"
                    Layout.alignment: Qt.AlignVCenter
                    onActivated: root.shiftInsightPage(1)
                }
            }

        }
    }
}
