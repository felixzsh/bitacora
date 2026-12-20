import QtQuick
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "js/Format.js" as Format

// Bar widget + popup panel for Activity Tracker.
// All aggregation happens in the Rust helper; this file only renders data.
BarWidget {
    id: root
    moduleName: "felixzsh.activity-tracker"

    readonly property var service: bar && bar.shell
        ? bar.shell.serviceFor(root.moduleName)
        : null
    readonly property string glyph: "󰔟"
    readonly property bool iconOnly: root.settingBool("iconOnly", false)

    property bool popupOpen: false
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

    onPopupOpenChanged: if (root.service) root.service.panelOpen = root.popupOpen
    onServiceChanged: if (root.service) root.service.panelOpen = root.popupOpen
    Component.onCompleted: if (root.service) root.service.panelOpen = root.popupOpen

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
    readonly property var week: root.report && root.report.week
        ? root.report.week : null
    readonly property var current: root.report && root.report.current
        ? root.report.current : null
    readonly property var categories: root.today && root.today.categories
        ? root.today.categories : []
    readonly property var apps: root.today && root.today.apps
        ? root.today.apps : []
    readonly property var segments: root.today && root.today.segments
        ? root.today.segments : []
    readonly property real todayTotal: root.today
        ? Number(root.today.total_seconds || 0) : 0
    readonly property var topApps: Format.topApps(root.apps, 6)
    readonly property real maxApp: root.apps.length > 0
        ? Number(root.apps[0].seconds || 0) : 0
    readonly property real otherSeconds: Format.restAppsSeconds(root.apps, 6)
    readonly property real weekMax: Format.maxSeconds(root.week ? root.week.days : [])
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

    function fmtDate(dateStr) {
        return Format.dateLabel(dateStr, Qt.locale(I18n.formatLocale))
    }

    function dayShort(dateStr) {
        return Format.dayShort(dateStr, Qt.locale(I18n.formatLocale))
    }

    function colorFor(hex, fallback) {
        return Format.validColor(hex) ? hex : fallback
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
            dir = "~/.config/omarchy/plugins/felixzsh.activity-tracker"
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
        var c = root.current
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
            } else if (b === Qt.MiddleButton) {
                if (root.service) root.service.refresh()
            } else {
                root.popupOpen = !root.popupOpen
            }
        }
    }

    PopupCard {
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

            // ---- Header ------------------------------------------------
            RowLayout {
                width: parent.width
                spacing: Style.space(10)

                Text {
                    textFormat: Text.PlainText
                    text: root.glyph
                    color: root.textColor
                    font.family: Style.font.family
                    font.pixelSize: Style.font.heading
                }
                Column {
                    spacing: 1
                    Text {
                        textFormat: Text.PlainText
                        text: strings.t("panel.title")
                        color: root.textColor
                        font.family: Style.font.family
                        font.pixelSize: Style.font.subtitle
                        font.bold: true
                    }
                    Text {
                        textFormat: Text.PlainText
                        text: root.report && root.report.date
                            ? root.fmtDate(root.report.date)
                            : strings.t("panel.today")
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.bodySmall
                    }
                }
                Item { Layout.fillWidth: true }
                Column {
                    spacing: 0
                    Layout.alignment: Qt.AlignRight
                    Text {
                        textFormat: Text.PlainText
                        text: root.fmtDuration(root.todayTotal)
                        horizontalAlignment: Text.AlignRight
                        color: root.textColor
                        font.family: Style.font.family
                        font.pixelSize: Style.font.heading
                        font.bold: true
                    }
                    Text {
                        textFormat: Text.PlainText
                        text: strings.t("panel.today")
                        horizontalAlignment: Text.AlignRight
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.bodySmall
                    }
                }
            }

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

            // ---- Current window ----------------------------------------
            Rectangle {
                visible: root.dataVisible
                width: parent.width
                height: statusRow.implicitHeight + Style.space(14)
                radius: Style.space(6)
                color: root.trackColor

                RowLayout {
                    id: statusRow
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: Style.space(10)
                    anchors.rightMargin: Style.space(10)
                    spacing: Style.space(8)

                    Rectangle {
                        width: Style.space(8)
                        height: width
                        radius: width / 2
                        color: root.current
                            ? root.colorFor(root.current.color, Commons.Color.accent)
                            : root.dimText
                    }
                    Column {
                        Layout.fillWidth: true
                        spacing: 1
                        Text {
                            width: parent.width
                            textFormat: Text.PlainText
                            text: root.current
                                ? Format.safeText(root.current.app, 48)
                                : strings.t("panel.noWindow")
                            color: root.textColor
                            font.family: Style.font.family
                            font.pixelSize: Style.font.body
                            font.bold: true
                            elide: Text.ElideRight
                        }
                        Text {
                            width: parent.width
                            textFormat: Text.PlainText
                            text: {
                                if (!root.current)
                                    return strings.t("panel.waiting")
                                var prefix = root.current.afk
                                    ? strings.t("panel.away") + " · " : ""
                                return prefix
                                    + Format.safeText(root.current.title, 80)
                            }
                            color: root.dimText
                            font.family: Style.font.family
                            font.pixelSize: Style.font.bodySmall
                            elide: Text.ElideRight
                        }
                    }
                    Text {
                        visible: !!root.current && !root.current.afk
                        textFormat: Text.PlainText
                        text: root.current
                            ? Format.safeText(
                                root.current.label || root.current.category, 24)
                            : ""
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.bodySmall
                        elide: Text.ElideRight
                        Layout.maximumWidth: Style.space(110)
                    }
                }
            }

            // ---- Categories --------------------------------------------
            Column {
                visible: root.dataVisible
                width: parent.width
                spacing: Style.space(6)

                SectionTitle { text: strings.t("panel.categories") }
                Text {
                    visible: root.todayTotal <= 0
                    width: parent.width
                    textFormat: Text.PlainText
                    text: strings.t("panel.empty")
                    color: root.dimText
                    font.family: Style.font.family
                    font.pixelSize: Style.font.bodySmall
                }
                Rectangle {
                    visible: root.categories.length > 0
                    width: parent.width
                    height: Style.space(10)
                    radius: height / 2
                    color: root.trackColor
                    clip: true

                    Row {
                        anchors.fill: parent
                        Repeater {
                            model: root.categories
                            Rectangle {
                                height: parent.height
                                width: root.todayTotal > 0
                                    ? parent.width
                                        * Math.max(0, Number(modelData.seconds) || 0)
                                        / root.todayTotal
                                    : 0
                                color: root.colorFor(modelData.color, Commons.Color.accent)
                            }
                        }
                    }
                }
                Grid {
                    visible: root.categories.length > 0
                    width: parent.width
                    columns: 2
                    columnSpacing: Style.space(12)
                    rowSpacing: Style.space(4)

                    Repeater {
                        model: root.categories.slice(0, 4)
                        Item {
                            width: (parent.width - parent.columnSpacing) / 2
                            height: legendRow.implicitHeight

                            RowLayout {
                                id: legendRow
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: Style.space(6)

                                Rectangle {
                                    width: Style.space(7)
                                    height: width
                                    radius: width / 2
                                    color: root.colorFor(
                                        modelData.color, Commons.Color.accent)
                                }
                                Text {
                                    Layout.fillWidth: true
                                    textFormat: Text.PlainText
                                    text: Format.safeText(
                                        modelData.label || modelData.id, 22)
                                    color: root.textColor
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.bodySmall
                                    elide: Text.ElideRight
                                }
                                Text {
                                    textFormat: Text.PlainText
                                    text: root.fmtDuration(modelData.seconds)
                                    color: root.dimText
                                    font.family: Style.font.family
                                    font.pixelSize: Style.font.bodySmall
                                }
                            }
                        }
                    }
                }
            }

            // ---- Top apps ----------------------------------------------
            Column {
                visible: root.dataVisible
                width: parent.width
                spacing: Style.space(5)

                SectionTitle { text: strings.t("panel.apps") }
                Repeater {
                    model: root.topApps
                    Item {
                        width: parent.width
                        height: appRow.implicitHeight + Style.space(8)

                        Rectangle {
                            anchors.fill: parent
                            radius: Style.space(4)
                            color: root.trackColor
                        }
                        Rectangle {
                            anchors.left: parent.left
                            anchors.top: parent.top
                            anchors.bottom: parent.bottom
                            width: root.maxApp > 0
                                ? Math.max(
                                    Style.space(4),
                                    parent.width
                                        * (Number(modelData.seconds) || 0)
                                        / root.maxApp)
                                : 0
                            radius: Style.space(4)
                            color: Util.alpha(
                                root.colorFor(modelData.color, Commons.Color.accent),
                                0.24)
                        }
                        RowLayout {
                            id: appRow
                            anchors.fill: parent
                            anchors.leftMargin: Style.space(8)
                            anchors.rightMargin: Style.space(8)
                            spacing: Style.space(8)

                            Rectangle {
                                width: Style.space(7)
                                height: width
                                radius: width / 2
                                color: root.colorFor(
                                    modelData.color, Commons.Color.accent)
                            }
                            Text {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: Format.safeText(modelData.app, 48)
                                color: root.textColor
                                font.family: Style.font.family
                                font.pixelSize: Style.font.body
                                elide: Text.ElideRight
                            }
                            Text {
                                textFormat: Text.PlainText
                                text: root.fmtDuration(modelData.seconds)
                                color: root.dimText
                                font.family: Style.font.family
                                font.pixelSize: Style.font.bodySmall
                            }
                        }
                    }
                }
                RowLayout {
                    visible: root.otherSeconds > 0
                    width: parent.width
                    spacing: Style.space(8)

                    Item { width: Style.space(7) }
                    Text {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        text: strings.t("panel.other")
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.bodySmall
                    }
                    Text {
                        textFormat: Text.PlainText
                        text: root.fmtDuration(root.otherSeconds)
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.bodySmall
                    }
                }
            }

            // ---- Day timeline ------------------------------------------
            Column {
                visible: root.dataVisible && root.todayTotal > 0
                width: parent.width
                spacing: Style.space(5)

                SectionTitle { text: strings.t("panel.timeline") }
                Rectangle {
                    id: timelineTrack
                    width: parent.width
                    height: Style.space(14)
                    radius: Style.space(4)
                    color: root.trackColor
                    clip: true

                    Item {
                        anchors.fill: parent
                        Repeater {
                            model: root.segments
                            Rectangle {
                                readonly property real dayMs: 86400000
                                readonly property real startFrac: Math.max(0,
                                    Math.min(1,
                                        (Number(modelData.start_ms)
                                            - Number(root.report.day_start_ms))
                                            / dayMs))
                                readonly property real endFrac: Math.max(0,
                                    Math.min(1,
                                        (Number(modelData.end_ms)
                                            - Number(root.report.day_start_ms))
                                            / dayMs))
                                x: timelineTrack.width * startFrac
                                width: Math.max(1,
                                    timelineTrack.width
                                        * Math.max(0, endFrac - startFrac))
                                height: timelineTrack.height
                                color: root.categoryColor(modelData.category)
                                opacity: 0.9
                            }
                        }
                        Rectangle {
                            width: 1
                            height: parent.height
                            color: Util.alpha(Commons.Color.popups.text, 0.7)
                            x: timelineTrack.width * Math.max(0, Math.min(1,
                                root.report
                                    ? (Number(root.report.now_ms)
                                        - Number(root.report.day_start_ms)) / 86400000
                                    : 0))
                        }
                    }
                }
                RowLayout {
                    width: parent.width
                    spacing: 0
                    Text {
                        textFormat: Text.PlainText
                        text: "00"
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.caption
                    }
                    Item { Layout.fillWidth: true }
                    Text {
                        textFormat: Text.PlainText
                        text: "06"
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.caption
                    }
                    Item { Layout.fillWidth: true }
                    Text {
                        textFormat: Text.PlainText
                        text: "12"
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.caption
                    }
                    Item { Layout.fillWidth: true }
                    Text {
                        textFormat: Text.PlainText
                        text: "18"
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.caption
                    }
                    Item { Layout.fillWidth: true }
                    Text {
                        textFormat: Text.PlainText
                        text: "24"
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.caption
                    }
                }
            }

            // ---- Week bars ---------------------------------------------
            Column {
                visible: root.dataVisible && root.week !== null
                    && root.week.days && root.week.days.length === 7
                width: parent.width
                spacing: Style.space(6)

                RowLayout {
                    width: parent.width
                    SectionTitle { text: strings.t("panel.week") }
                    Item { Layout.fillWidth: true }
                    Text {
                        textFormat: Text.PlainText
                        text: strings.t("panel.avg").arg(
                            root.fmtDuration(root.week
                                ? root.week.avg_seconds : 0))
                        color: root.dimText
                        font.family: Style.font.family
                        font.pixelSize: Style.font.bodySmall
                    }
                }
                RowLayout {
                    width: parent.width
                    spacing: Style.space(6)

                    Repeater {
                        model: root.week ? root.week.days : []
                        Column {
                            Layout.fillWidth: true
                            spacing: Style.space(3)

                            Item {
                                width: parent.width
                                height: Style.space(38)
                                Rectangle {
                                    anchors.bottom: parent.bottom
                                    width: parent.width
                                    height: root.weekMax > 0
                                        ? Math.max(Style.space(2),
                                            parent.height
                                                * (Number(modelData.total_seconds) || 0)
                                                / root.weekMax)
                                        : Style.space(2)
                                    radius: Style.space(2)
                                    color: root.colorFor(
                                        modelData.color, Commons.Color.accent)
                                    opacity: modelData.is_today
                                        ? 1.0
                                        : (Number(modelData.total_seconds) > 0
                                            ? 0.6 : 0.25)
                                }
                            }
                            Text {
                                width: parent.width
                                horizontalAlignment: Text.AlignHCenter
                                textFormat: Text.PlainText
                                text: root.dayShort(modelData.date)
                                color: modelData.is_today
                                    ? root.textColor : root.dimText
                                font.family: Style.font.family
                                font.pixelSize: Style.font.caption
                                font.bold: modelData.is_today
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
                    value: root.today
                        ? root.fmtDuration(root.today.longest_session_seconds)
                        : strings.t("insights.none")
                    caption: root.today && root.today.longest_session_app
                        ? Format.safeText(root.today.longest_session_app, 20)
                        : strings.t("insights.none")
                }
                StatCard {
                    title: strings.t("insights.switches")
                    value: root.today
                        ? root.fmtNum(root.today.switches || 0)
                        : strings.t("insights.none")
                    caption: strings.t("insights.today")
                }
                StatCard {
                    title: strings.t("insights.peakHour")
                    value: root.today
                        && root.today.peak_hour !== null
                        && root.today.peak_hour !== undefined
                        ? Format.hourLabel(root.today.peak_hour)
                        : strings.t("insights.none")
                    caption: strings.t("insights.today")
                }
            }

            // ---- Footer ------------------------------------------------
            RowLayout {
                visible: root.dataVisible
                width: parent.width

                Text {
                    textFormat: Text.PlainText
                    text: {
                        if (!root.today) return ""
                        var afk = Number(root.today.afk_seconds) || 0
                        return afk > 0
                            ? strings.t("panel.afkTime").arg(root.fmtDuration(afk))
                            : ""
                    }
                    color: root.dimText
                    font.family: Style.font.family
                    font.pixelSize: Style.font.caption
                }
                Item { Layout.fillWidth: true }
                Text {
                    textFormat: Text.PlainText
                    text: strings.t("panel.hint")
                    color: root.dimText
                    font.family: Style.font.family
                    font.pixelSize: Style.font.caption
                }
            }
        }
    }
}
