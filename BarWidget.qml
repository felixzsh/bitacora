import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "js/Format.js" as Format

// Bar widget + popup panel for Bitacora.
// All aggregation happens in the Rust helper; this file only renders data.
BarWidget {
    id: root
    moduleName: "felixzsh.bitacora"

    readonly property var service: bar && bar.shell
        ? bar.shell.serviceFor(root.moduleName)
        : null
    readonly property string glyph: "󰔟"
    readonly property bool iconOnly: root.settingBool("iconOnly", false)

    // KeyboardPanel normally aligns by the bar slot (right slot = flush right).
    // Forward the bar API but report no section alignment so the card stays
    // centered under the widget, as the regular PopupCard did.
    property QtObject panelBar: QtObject {
        readonly property var source: root.bar
        readonly property var activePopout: source ? source.activePopout : null
        readonly property int barSize: source ? source.barSize : 0
        readonly property var clickTargets: source ? source.clickTargets : null
        readonly property var layoutConfig: source ? source.layoutConfig : null
        readonly property string position: source
            ? String(source.position || "top") : "top"
        function barSizeFor(name) {
            return source && typeof source.barSizeFor === "function"
                ? source.barSizeFor(name) : barSize
        }
        function notePopoutCard(card) {
            if (source && typeof source.notePopoutCard === "function")
                source.notePopoutCard(card)
        }
        function popoutAlignOf(owner) { return "" }
        function popoutCardFor(owner) {
            return source && typeof source.popoutCardFor === "function"
                ? source.popoutCardFor(owner) : null
        }
        function releasePopout(owner) {
            if (source && typeof source.releasePopout === "function")
                source.releasePopout(owner)
        }
        function requestPopout(owner) {
            if (source && typeof source.requestPopout === "function")
                source.requestPopout(owner)
        }
        function targetBelongsToWindow(target, window) {
            return source && typeof source.targetBelongsToWindow === "function"
                ? source.targetBelongsToWindow(target, window) : true
        }
    }

    property bool popupOpen: false
    property bool editorOpen: false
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
        if (!root.popupOpen)
            root.editorOpen = false
    }
    onServiceChanged: if (root.service) root.service.panelOpen = root.popupOpen
    Component.onCompleted: if (root.service) root.service.panelOpen = root.popupOpen

    Translations {
        id: strings
        directory: Qt.resolvedUrl("i18n")
    }
    readonly property var uiStrings: strings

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
    // Set by clicking a ring slice; filters Top apps only.
    property string categoryFilter: ""
    readonly property var selection: root.service ? root.service.selection : null
    readonly property var stats: root.selection ? root.selection : root.today
    readonly property var categories: root.stats && root.stats.categories
        ? root.stats.categories : []
    readonly property var apps: root.stats && root.stats.apps
        ? root.stats.apps : []
    readonly property real todayTotal: root.today
        ? Number(root.today.total_seconds || 0) : 0
    readonly property real statsTotal: root.stats
        ? Number(root.stats.total_seconds || 0) : 0
    readonly property var topApps: Format.topApps(root.filteredApps, 6)
    readonly property real maxApp: root.filteredApps.length > 0
        ? Number(root.filteredApps[0].seconds || 0) : 0
    readonly property real otherSeconds: Format.restAppsSeconds(root.filteredApps, 6)
    readonly property var appList: {
        var out = []
        var top = root.topApps || []
        for (var i = 0; i < top.length; ++i)
            out.push(top[i])
        if (root.otherSeconds > 0)
            out.push({
                app: strings.t("panel.other"),
                seconds: root.otherSeconds,
                color: "",
                isOther: true
            })
        return out
    }
    readonly property real appRowMax: Math.max(root.maxApp, root.otherSeconds)
    readonly property var chart: root.report && root.report.chart
        ? root.report.chart : null
    readonly property var chartBars: root.chart && root.chart.bars
        ? root.chart.bars : []
    readonly property string chartView: root.chart && root.chart.view
        ? String(root.chart.view)
        : (root.service ? root.service.view : "day")
    readonly property real chartMax: {
        var max = 0
        for (var i = 0; i < root.chartBars.length; ++i) {
            var v = Number(root.chartBars[i].seconds) || 0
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
    readonly property real ringSize: Style.space(132)
    readonly property real ringThickness: Style.space(18)
    readonly property var categorySlices: {
        var list = root.categories || []
        var total = 0
        for (var i = 0; i < list.length; ++i)
            total += Math.max(0, Number(list[i].seconds) || 0)
        if (total <= 0)
            return []
        var out = []
        var acc = 0
        for (var j = 0; j < list.length; ++j) {
            var secs = Math.max(0, Number(list[j].seconds) || 0)
            if (secs <= 0)
                continue
            var start = acc / total
            acc += secs
            out.push({
                id: list[j].id,
                label: Format.safeText(list[j].label || list[j].id, 28),
                color: root.colorFor(list[j].color, Commons.Color.accent),
                seconds: secs,
                startFrac: start,
                endFrac: acc / total
            })
        }
        return out
    }
    readonly property string activeCategory: {
        if (!root.categoryFilter)
            return ""
        var slices = root.categorySlices
        for (var i = 0; i < slices.length; ++i)
            if (slices[i].id === root.categoryFilter)
                return root.categoryFilter
        return ""
    }
    readonly property var filteredApps: {
        var list = root.apps || []
        var cat = root.activeCategory
        if (!cat)
            return list
        var meta = root.categoryMeta(cat)
        var out = []
        for (var i = 0; i < list.length; ++i) {
            var app = list[i]
            var secs = 0
            var by = app.by_category
            if (by && by.length) {
                for (var j = 0; j < by.length; ++j) {
                    if (by[j].id === cat) {
                        secs = Number(by[j].seconds) || 0
                        break
                    }
                }
            } else if (app.category === cat) {
                secs = Number(app.seconds) || 0
            }
            if (secs > 0) {
                out.push({
                    app: app.app,
                    seconds: secs,
                    category: cat,
                    label: meta.label,
                    color: meta.color,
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
    readonly property bool setupVisible: !root.report
        && (!root.service || !!root.service.error)
    readonly property bool loadingVisible: !!root.service && !root.report
        && !root.service.error
    readonly property bool noDataVisible: !!root.report
        && root.report.available !== true

    function fmtNum(v) {
        return I18n.formatNumber(Number(v) || 0)
    }

    function fmtDuration(sec) {
        return Format.duration(sec, root.fmtNum)
    }

    function dayShort(dateStr) {
        return Format.dayShort(dateStr, Qt.locale(I18n.formatLocale))
    }

    function chartPeriodLabel() {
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
        return (Number(bar.seconds) || 0) > 0 ? 0.52 : 0.22
    }

    function ringTooltipText(slice) {
        if (!slice)
            return ""
        var pct = root.statsTotal > 0
            ? Math.round(slice.seconds / root.statsTotal * 100) : 0
        return slice.label + "\n" + root.fmtDuration(slice.seconds)
            + " · " + root.fmtNum(pct) + "%"
    }

    function chartTooltipText(bar, index) {
        if (!bar)
            return ""
        var label
        if (root.chartView === "day")
            label = Format.hourShort(index) + ":00 – "
                + Format.hourShort((index + 1) % 24) + ":00"
        else
            label = Format.dateLabel(bar.date, Qt.locale(I18n.formatLocale))
        var seconds = Number(bar.seconds) || 0
        var value
        if (seconds <= 0 && bar.is_future === true)
            value = strings.t("chart.future")
        else if (seconds <= 0)
            value = strings.t("chart.noActivity")
        else
            value = root.fmtDuration(seconds)
        return label + "\n" + value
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

    function toggleBarSelection(index) {
        if (!root.service || index < 0 || index >= root.chartBars.length)
            return
        var bar = root.chartBars[index]
        var s = root.barStartMs(bar, index)
        var e = root.barEndMs(bar, index)
        if (s < 0 || e <= s)
            return
        if (root.service.selectionStartMs === s
                && root.service.selectionEndMs === e)
            root.service.clearSelection()
        else
            root.service.selectRange(s, e)
    }

    function colorFor(hex, fallback) {
        return Format.validColor(hex) ? hex : fallback
    }

    function categoryMeta(id) {
        var list = root.categories || []
        for (var i = 0; i < list.length; ++i) {
            if (list[i].id === id) {
                return {
                    label: String(list[i].label || list[i].id),
                    color: root.colorFor(list[i].color, Commons.Color.accent)
                }
            }
        }
        return { label: String(id || ""), color: Commons.Color.accent }
    }

    function ringSliceAt(mx, my) {
        var list = root.categorySlices
        if (!list || list.length === 0)
            return -1
        var cx = root.ringSize / 2
        var cy = root.ringSize / 2
        var dx = mx - cx
        var dy = my - cy
        var dist = Math.sqrt(dx * dx + dy * dy)
        var ro = root.ringSize / 2 - 1
        var ri = ro - root.ringThickness
        if (dist < ri || dist > ro)
            return -1
        var ang = Math.atan2(dy, dx) + Math.PI / 2
        if (ang < 0)
            ang += Math.PI * 2
        var frac = ang / (Math.PI * 2)
        for (var i = 0; i < list.length; ++i) {
            if (frac >= list[i].startFrac && frac <= list[i].endFrac)
                return i
        }
        return -1
    }

    function toggleCategoryFilter(index) {
        if (index < 0 || index >= root.categorySlices.length)
            return
        var id = root.categorySlices[index].id
        root.categoryFilter = root.activeCategory === id ? "" : id
    }

    function categoryColor(id) {
        var list = root.categories || []
        for (var i = 0; i < list.length; ++i)
            if (list[i].id === id)
                return root.colorFor(list[i].color, Commons.Color.accent)
        return Commons.Color.accent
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
            dir = "~/.config/omarchy/plugins/felixzsh.bitacora"
        return dir + "/install.sh"
    }

    readonly property string label: {
        if (!root.report)
            return root.service && root.service.loading ? "…" : "—"
        return root.fmtDuration(root.todayTotal)
    }

    readonly property string tooltipText: {
        if (!root.service && !root.report)
            return strings.t("tooltip.unavailable")
        if (root.service && root.service.error && !root.report)
            return strings.t("tooltip.error")
        var total = root.fmtDuration(root.todayTotal)
        var c = root.report && root.report.current ? root.report.current : null
        if (c && c.app) {
            var app = Format.safeText(c.app, 40)
            var label = Format.safeText(c.label || c.category || "", 30)
            return strings.t("tooltip.current").arg(app).arg(label).arg(total)
        }
        return strings.t("tooltip.today").arg(total)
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
                color: root.textColor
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
        signal activated()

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
            cursorShape: Qt.PointingHandCursor
            onClicked: seg.activated()
        }
    }

    component NavButton: Rectangle {
        id: nav
        property string glyph: "‹"
        signal activated()

        implicitWidth: Style.space(22)
        implicitHeight: Style.space(22)
        radius: Style.space(4)
        color: navArea.containsMouse || navArea.pressed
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
            onTriggered: repeatTimer.start()
        }
        Timer {
            id: repeatTimer
            interval: 110
            repeat: true
            onTriggered: nav.activated()
        }

        MouseArea {
            id: navArea
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onPressed: {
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

    implicitWidth: button.implicitWidth
    implicitHeight: button.implicitHeight

    WidgetButton {
        id: button
        anchors.fill: parent
        bar: root.bar
        text: root.iconOnly
            ? root.glyph
            : root.glyph + " " + root.label
        tooltipText: root.tooltipText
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
        bar: root.panelBar
        owner: root
        open: root.popupOpen
        focusTarget: root.editorOpen ? categoryEditor : null
        contentWidth: popup.fittedContentWidth(Style.space(420))
        contentHeight: popup.fittedContentHeight(root.editorOpen
            ? categoryEditor.implicitHeight : content.implicitHeight)

        Column {
            id: content
            width: parent.width
            visible: !root.editorOpen
            spacing: Style.space(12)

            // ---- Setup / error -----------------------------------------
            Column {
                visible: root.setupVisible
                width: parent.width
                spacing: Style.space(8)

                Text {
                    width: parent.width
                    textFormat: Text.PlainText
                    text: strings.t("panel.setupTitle")
                    color: root.textColor
                    font.family: Style.font.family
                    font.pixelSize: Style.font.subtitle
                    font.bold: true
                }
                Text {
                    width: parent.width
                    textFormat: Text.PlainText
                    text: strings.t("panel.setupHint")
                    color: root.dimText
                    font.family: Style.font.family
                    font.pixelSize: Style.font.bodySmall
                    wrapMode: Text.Wrap
                }
                Rectangle {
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
                    visible: !!root.service && !!root.service.error
                    width: parent.width
                    textFormat: Text.PlainText
                    text: root.service
                        ? Format.safeText(root.service.error, 260)
                        : ""
                    color: Commons.Color.urgent
                    font.family: Style.font.family
                    font.pixelSize: Style.font.caption
                    wrapMode: Text.Wrap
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
                visible: root.dataVisible && root.chartBars.length > 0
                width: parent.width
                spacing: Style.space(6)

                RowLayout {
                    width: parent.width
                    spacing: Style.space(6)

                    Row {
                        spacing: 2
                        SegmentButton {
                            label: strings.t("panel.day")
                            selected: root.chartView === "day"
                            onActivated: if (root.service) root.service.setView("day")
                        }
                        SegmentButton {
                            label: strings.t("panel.week")
                            selected: root.chartView === "week"
                            onActivated: if (root.service) root.service.setView("week")
                        }
                        SegmentButton {
                            label: strings.t("panel.month")
                            selected: root.chartView === "month"
                            onActivated: if (root.service) root.service.setView("month")
                        }
                    }
                    Item { Layout.fillWidth: true }
                    RowLayout {
                        spacing: Style.space(2)
                        NavButton {
                            glyph: "‹"
                            onActivated: if (root.service) root.service.shiftPeriod(-1)
                        }
                        Text {
                            textFormat: Text.PlainText
                            text: root.chartPeriodLabel()
                            color: root.textColor
                            font.family: Style.font.family
                            font.pixelSize: Style.font.body
                            font.bold: true
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideRight
                            Layout.preferredWidth: Style.space(124)
                        }
                        NavButton {
                            glyph: "›"
                            onActivated: if (root.service) root.service.shiftPeriod(1)
                        }
                    }
                }

                Item {
                    id: chartArea
                    width: parent.width
                    height: chartRow.height

                    readonly property real barWidth: root.chartBars.length > 0
                        ? Math.max(1,
                            (width - (root.chartBars.length - 1)
                                * root.chartSpacing)
                                / root.chartBars.length)
                        : 0
                    readonly property real slot: root.chartBars.length > 0
                        ? (width + root.chartSpacing) / root.chartBars.length
                        : 1
                    readonly property int hoveredIndex: chartMouse.containsMouse
                        && width > 0 && root.chartBars.length > 0
                        ? Math.max(0, Math.min(root.chartBars.length - 1,
                            Math.floor(chartMouse.mouseX / slot)))
                        : -1
                    readonly property var hoveredBar: hoveredIndex >= 0
                        ? root.chartBars[hoveredIndex] : null
                    readonly property int selectedIndex: {
                        if (!root.service || root.service.selectionStartMs < 0)
                            return -1
                        for (var i = 0; i < root.chartBars.length; ++i)
                            if (root.isBarSelected(root.chartBars[i], i))
                                return i
                        return -1
                    }

                    Rectangle {
                        visible: chartArea.selectedIndex >= 0
                        x: chartArea.selectedIndex * (chartArea.barWidth
                            + root.chartSpacing) - 1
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
                        x: chartArea.hoveredIndex * (chartArea.barWidth
                            + root.chartSpacing) - 1
                        y: -Style.space(2)
                        width: chartArea.barWidth + 2
                        height: chartArea.height + Style.space(4)
                        radius: Style.space(2)
                        color: Util.alpha(Commons.Color.popups.text, 0.10)
                    }

                    Row {
                        id: chartRow
                        width: parent.width
                        spacing: root.chartSpacing

                        Repeater {
                            model: root.chartBars
                            Column {
                                width: chartArea.barWidth
                                spacing: Style.space(3)

                                Item {
                                    width: parent.width
                                    height: Style.space(46)

                                    Rectangle {
                                        anchors.bottom: parent.bottom
                                        width: parent.width
                                        height: root.chartMax > 0
                                            ? Math.max(Style.space(2),
                                                parent.height
                                                    * (Number(modelData.seconds) || 0)
                                                    / root.chartMax)
                                            : Style.space(2)
                                        radius: Math.min(Style.space(2), width / 2)
                                        color: Commons.Color.accent
                                        opacity: root.isBarSelected(modelData, index)
                                            ? 1.0
                                            : root.chartBarOpacity(modelData)
                                    }
                                }
                                Text {
                                    visible: root.showChartBarLabel(modelData, index)
                                    width: parent.width
                                    horizontalAlignment: Text.AlignHCenter
                                    textFormat: Text.PlainText
                                    text: root.chartBarLabel(modelData, index)
                                    color: root.isBarSelected(modelData, index)
                                        ? root.textColor : root.dimText
                                    font.family: Style.font.family
                                    font.pixelSize: root.chartView === "month"
                                        ? Math.max(8, Style.font.caption - 1)
                                        : Style.font.caption
                                    font.bold: root.isBarSelected(modelData, index)
                                }
                            }
                        }
                    }

                    Canvas {
                        id: nowLine
                        visible: root.chartCurrentIndex >= 0
                        x: root.chartCurrentIndex * (chartArea.barWidth
                            + root.chartSpacing)
                            + chartArea.barWidth / 2 - width / 2
                        y: -Style.space(2)
                        width: 1
                        height: Style.space(46) + Style.space(4)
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
                            function onTextColorChanged() { nowLine.requestPaint() }
                        }
                        onHeightChanged: requestPaint()
                    }

                    MouseArea {
                        id: chartMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: root.service
                            ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: root.toggleBarSelection(chartArea.hoveredIndex)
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
                            ? root.chartTooltipText(chartArea.hoveredBar,
                                chartArea.hoveredIndex)
                            : ""
                    }
                }

                Text {
                    width: parent.width
                    textFormat: Text.PlainText
                    text: strings.t("panel.periodTotal").arg(
                        root.fmtDuration(root.chart
                            ? root.chart.total_seconds : 0))
                    color: root.dimText
                    font.family: Style.font.family
                    font.pixelSize: Style.font.caption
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
                    visible: root.statsTotal > 0
                        && root.categorySlices.length > 0
                    width: parent.width
                    readonly property real gap: Style.space(12)
                    readonly property real columnWidth: (width - gap) / 2
                    height: titlesRow.height + Style.space(6) + root.ringSize

                    Item {
                        id: titlesRow
                        width: parent.width
                        height: Math.max(catTitle.implicitHeight,
                            appsTitle.implicitHeight,
                            catEditorButton.height, Style.space(28))

                        SectionTitle {
                            id: catTitle
                            x: 0
                            anchors.verticalCenter: parent.verticalCenter
                            text: strings.t("panel.categories")
                        }
                        Rectangle {
                            id: catEditorButton
                            x: vizRow.columnWidth - width
                            anchors.verticalCenter: parent.verticalCenter
                            width: Style.space(28)
                            height: Style.space(28)
                            radius: 0
                            color: "transparent"
                            border.width: 0
                            Text {
                                anchors.centerIn: parent
                                textFormat: Text.PlainText
                                text: "󰒓"
                                color: catEditorMouse.containsMouse
                                    ? root.textColor
                                    : Util.alpha(Commons.Color.popups.text, 0.50)
                                font.family: Style.font.family
                                font.pixelSize: Style.font.subtitle
                            }
                            MouseArea {
                                id: catEditorMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.editorOpen = true
                                    categoryEditor.activate()
                                    Qt.callLater(function () {
                                        if (categoryEditor)
                                            categoryEditor.forceActiveFocus()
                                        if (typeof popup.beginFocusPrime === "function")
                                            popup.beginFocusPrime()
                                    })
                                }
                            }
                        }
                        SectionTitle {
                            id: appsTitle
                            x: vizRow.width - vizRow.columnWidth
                            anchors.verticalCenter: parent.verticalCenter
                            text: strings.t("panel.apps")
                        }
                        PanelToolTip {
                            visible: catEditorMouse.containsMouse
                            delay: 450
                            fontFamily: Style.font.family
                            x: Math.max(0, Math.min(titlesRow.width - width,
                                catEditorButton.x
                                    + (catEditorButton.width - width) / 2))
                            y: -height - Style.space(4)
                            text: strings.t("editor.open")
                        }
                    }

                    Item {
                        id: ringSlot
                        x: 0
                        y: titlesRow.height + Style.space(6)
                        width: vizRow.columnWidth
                        height: root.ringSize

                        Item {
                            id: ringItem
                            anchors.centerIn: parent
                            width: root.ringSize
                            height: root.ringSize

                            Canvas {
                                id: ringCanvas
                                anchors.fill: parent
                                property var slices: root.categorySlices
                                property int hovered: ringMouse.hoveredIndex
                                property string selected: root.activeCategory
                                property color track: root.trackColor
                                onSlicesChanged: requestPaint()
                                onHoveredChanged: requestPaint()
                                onSelectedChanged: requestPaint()
                                onTrackChanged: requestPaint()
                                onWidthChanged: requestPaint()
                                onPaint: {
                                    var ctx = getContext("2d")
                                    ctx.clearRect(0, 0, width, height)
                                    var cx = width / 2
                                    var cy = height / 2
                                    var ro = Math.min(width, height) / 2 - 1
                                    var ri = ro - root.ringThickness
                                    ctx.beginPath()
                                    ctx.arc(cx, cy, (ro + ri) / 2, 0, Math.PI * 2)
                                    ctx.lineWidth = root.ringThickness
                                    ctx.strokeStyle = track
                                    ctx.stroke()
                                    var list = slices || []
                                    var selectedId = selected || ""
                                    var gap = list.length > 1 ? 0.03 : 0
                                    for (var i = 0; i < list.length; ++i) {
                                        var s = list[i]
                                        var a0 = s.startFrac * Math.PI * 2
                                            - Math.PI / 2 + gap / 2
                                        var a1 = s.endFrac * Math.PI * 2
                                            - Math.PI / 2 - gap / 2
                                        if (a1 <= a0)
                                            continue
                                        ctx.beginPath()
                                        ctx.arc(cx, cy, ro - 1, a0, a1, false)
                                        ctx.arc(cx, cy, ri + 1, a1, a0, true)
                                        ctx.closePath()
                                        var alpha = 1.0
                                        if (hovered >= 0)
                                            alpha = hovered === i ? 1.0 : 0.32
                                        else if (selectedId.length > 0)
                                            alpha = s.id === selectedId ? 1.0 : 0.32
                                        ctx.globalAlpha = alpha
                                        ctx.fillStyle = s.color
                                        ctx.fill()
                                        if (hovered < 0 && selectedId.length > 0
                                                && s.id === selectedId) {
                                            ctx.globalAlpha = 0.9
                                            ctx.lineWidth = 1.5
                                            ctx.strokeStyle = root.textColor
                                            ctx.stroke()
                                        }
                                    }
                                    ctx.globalAlpha = 1.0
                                }
                            }

                            Column {
                                anchors.centerIn: ringCanvas
                                spacing: 0

                                Text {
                                    textFormat: Text.PlainText
                                    text: root.fmtDuration(root.statsTotal)
                                    color: root.textColor
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.body
                                    font.bold: true
                                }
                            }

                            MouseArea {
                                id: ringMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                property int hoveredIndex: -1

                                function updateHover(mx, my) {
                                    var list = root.categorySlices
                                    if (!list || list.length === 0) {
                                        hoveredIndex = -1
                                        return
                                    }
                                    var cx = width / 2
                                    var cy = height / 2
                                    var dx = mx - cx
                                    var dy = my - cy
                                    var dist = Math.sqrt(dx * dx + dy * dy)
                                    var ro = Math.min(width, height) / 2 - 1
                                    var ri = ro - root.ringThickness
                                    if (dist < ri || dist > ro) {
                                        hoveredIndex = -1
                                        return
                                    }
                                    var ang = Math.atan2(dy, dx) + Math.PI / 2
                                    if (ang < 0)
                                        ang += Math.PI * 2
                                    var frac = ang / (Math.PI * 2)
                                    hoveredIndex = -1
                                    for (var i = 0; i < list.length; ++i) {
                                        if (frac >= list[i].startFrac
                                                && frac <= list[i].endFrac) {
                                            hoveredIndex = i
                                            return
                                        }
                                    }
                                }

                                onPositionChanged: function (mouse) {
                                    updateHover(mouse.x, mouse.y)
                                }
                                onClicked: function (mouse) {
                                    root.toggleCategoryFilter(
                                        root.ringSliceAt(mouse.x, mouse.y))
                                }
                                onExited: hoveredIndex = -1
                            }

                            PanelToolTip {
                                visible: ringMouse.hoveredIndex >= 0
                                    && ringMouse.hoveredIndex
                                        < root.categorySlices.length
                                delay: 0
                                fontFamily: Style.font.family
                                x: Math.max(0, Math.min(ringItem.width - width,
                                    ringItem.width / 2 - width / 2))
                                y: -height - Style.space(6)
                                text: visible
                                    ? root.ringTooltipText(
                                        root.categorySlices[ringMouse.hoveredIndex])
                                    : ""
                            }
                        }
                    }

                    ListView {
                        id: appsList
                        x: ringSlot.width + vizRow.gap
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
                            width: appsList.width - Style.space(6)
                            height: Style.space(26)

                            Rectangle {
                                anchors.fill: parent
                                radius: Style.space(4)
                                color: root.trackColor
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
                                    text: root.fmtDuration(modelData.seconds)
                                    color: root.dimText
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.caption
                                }
                            }
                        }
                    }
                }
            }

            // ---- Insights ----------------------------------------------
            RowLayout {
                visible: root.dataVisible
                width: parent.width
                spacing: Style.space(6)

                StatCard {
                    title: strings.t("insights.longest")
                    value: root.stats
                        ? root.fmtDuration(root.stats.longest_session_seconds)
                        : strings.t("insights.none")
                    caption: root.stats && root.stats.longest_session_app
                        ? Format.safeText(root.stats.longest_session_app, 20)
                        : strings.t("insights.none")
                }
                StatCard {
                    title: strings.t("insights.switches")
                    value: root.stats
                        ? root.fmtNum(root.stats.switches || 0)
                        : strings.t("insights.none")
                    caption: root.selection
                        ? strings.t("insights.selected")
                        : strings.t("insights.today")
                }
                StatCard {
                    title: strings.t("insights.peakHour")
                    value: root.stats
                        && root.stats.peak_hour !== null
                        && root.stats.peak_hour !== undefined
                        ? Format.hourLabel(root.stats.peak_hour)
                        : strings.t("insights.none")
                    caption: root.selection
                        ? strings.t("insights.selected")
                        : strings.t("insights.today")
                }
            }

            // ---- Footer ------------------------------------------------
            Text {
                visible: root.dataVisible && !!root.stats
                    && Number(root.stats.afk_seconds) > 0
                width: parent.width
                textFormat: Text.PlainText
                text: root.stats
                    ? strings.t("panel.afkTime").arg(
                        root.fmtDuration(root.stats.afk_seconds))
                    : ""
                color: root.dimText
                font.family: Style.font.family
                font.pixelSize: Style.font.caption
            }
        }

        CategoryEditor {
            id: categoryEditor
            visible: root.editorOpen
            width: parent.width
            service: root.service
            strings: root.uiStrings
            maxBodyHeight: popup.availableCardHeight > 0
                ? Math.max(260, Math.min(620,
                    popup.availableCardHeight - Style.space(78)))
                : 540
            onCloseRequested: root.editorOpen = false
        }
    }
}
