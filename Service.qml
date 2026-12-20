import QtQuick
import Quickshell
import Quickshell.Io

// Shared service for the Bitacora plugin: runs `bitacora report` on a timer,
// keeps the parsed JSON and exposes it to the bar widget.
Item {
    id: root

    // Injected by omarchy-shell.
    property var shell: null

    // Set by the bar widget so the report refreshes faster while the panel
    // is open.
    property bool panelOpen: false

    readonly property string home: Quickshell.env("HOME")
    readonly property string binPath: {
        var custom = Quickshell.env("BITACORA_BIN")
        return custom && custom.length > 0
            ? custom
            : root.home + "/.local/bin/bitacora"
    }
    readonly property string configPath: {
        var custom = Quickshell.env("BITACORA_CONFIG")
        return custom && custom.length > 0
            ? custom
            : root.home + "/.config/bitacora/config.toml"
    }
    // Written by dev/mock.sh on local installs; read on every refresh.
    readonly property string mockPath: root.home
        + "/.config/bitacora/mock-report.json"
    readonly property string mockScript: {
        var url = String(Qt.resolvedUrl("tests/mock-report.sh"))
        return url.indexOf("file://") === 0 ? url.slice(7) : url
    }

    // Chart selection and navigation, owned by the panel controls.
    property string view: "day"
    property string anchor: ""
    property double selectionStartMs: -1
    property double selectionEndMs: -1
    property bool pendingRefresh: false

    property var report: null
    property bool loading: false
    property string error: ""
    property string stdoutText: ""
    property string stderrText: ""
    property double lastUpdated: 0

    // ActivityWatch's own category settings, edited from the panel.
    signal categoriesLoaded()
    signal categoriesSaved()
    property var awSettings: null
    property bool categoriesLoading: false
    property bool categoriesSaving: false
    property string categoriesError: ""
    property string categoriesStdout: ""
    property string categoriesStderr: ""

    readonly property bool ready: report !== null
    readonly property bool available: !!report && report.available === true
    readonly property var today: report && report.today ? report.today : null
    readonly property var week: report && report.week ? report.week : null
    readonly property var current: report && report.current ? report.current : null
    readonly property var chart: report && report.chart ? report.chart : null
    readonly property var selection: report && report.selection
        ? report.selection : null
    readonly property double todaySeconds: today ? Number(today.total_seconds || 0) : 0

    function setView(next) {
        if (next !== "day" && next !== "week" && next !== "month")
            return
        if (root.view === next)
            return
        root.view = next
        root.selectionStartMs = -1
        root.selectionEndMs = -1
        root.refresh()
    }

    function selectRange(startMs, endMs) {
        root.selectionStartMs = startMs
        root.selectionEndMs = endMs
        root.refresh()
    }

    function clearSelection() {
        if (root.selectionStartMs < 0 && root.selectionEndMs < 0)
            return
        root.selectionStartMs = -1
        root.selectionEndMs = -1
        root.refresh()
    }

    function parseDate(value) {
        var parts = String(value || "").split("-")
        if (parts.length !== 3)
            return null
        var d = new Date(Number(parts[0]), Number(parts[1]) - 1,
            Number(parts[2]))
        return isNaN(d.getTime()) ? null : d
    }

    function dateKey(d) {
        var m = d.getMonth() + 1
        var day = d.getDate()
        return d.getFullYear() + "-" + (m < 10 ? "0" : "") + m
            + "-" + (day < 10 ? "0" : "") + day
    }

    function shiftPeriod(delta) {
        var base = root.parseDate(root.anchor)
        if (!base && root.chart)
            base = root.parseDate(root.chart.anchor)
        if (!base && root.report)
            base = root.parseDate(root.report.date)
        if (!base)
            base = new Date()
        base.setHours(12, 0, 0, 0)
        if (root.view === "week") {
            base.setDate(base.getDate() + 7 * delta)
        } else if (root.view === "month") {
            base.setDate(1)
            base.setMonth(base.getMonth() + delta)
        } else {
            base.setDate(base.getDate() + delta)
        }
        root.anchor = root.dateKey(base)
        if (root.view === "day") {
            // Moving day by day in Day view also selects that whole day, so
            // everything below follows the day being viewed.
            var startDay = new Date(base.getFullYear(), base.getMonth(),
                base.getDate(), 0, 0, 0, 0)
            var endDay = new Date(base.getFullYear(), base.getMonth(),
                base.getDate() + 1, 0, 0, 0, 0)
            root.selectionStartMs = startDay.getTime()
            root.selectionEndMs = endDay.getTime()
        } else {
            root.selectionStartMs = -1
            root.selectionEndMs = -1
        }
        root.refresh()
    }

    function loadAwSettings() {
        if (categoryProc.running)
            return
        root.categoriesLoading = true
        root.categoriesError = ""
        root.categoriesStdout = ""
        root.categoriesStderr = ""
        categoryProc.command = [
            "/bin/bash", "-c", 'bin="$1"; shift; exec "$bin" "$@"',
            "bitacora", root.binPath, "categories", "get",
            "--config", root.configPath
        ]
        categoryProc.running = true
    }

    function saveAwSettings(payload) {
        if (categoryProc.running)
            return
        root.categoriesSaving = true
        root.categoriesError = ""
        root.categoriesStdout = ""
        root.categoriesStderr = ""
        var data = typeof payload === "string"
            ? payload : JSON.stringify(payload)
        categoryProc.command = [
            "/bin/bash", "-c", 'bin="$1"; shift; exec "$bin" "$@"',
            "bitacora", root.binPath, "categories", "save",
            "--config", root.configPath, "--data", data
        ]
        categoryProc.running = true
    }

    function refresh() {
        if (proc.running) {
            root.pendingRefresh = true
            return
        }
        root.loading = true
        root.stdoutText = ""
        root.stderrText = ""
        // Go through bash so a missing binary exits with a normal error
        // instead of leaving QML's Process stuck in loading. In local mock
        // mode the script generates a report for the selected view/anchor;
        // otherwise the watcher binary asks ActivityWatch. Extra arguments
        // carry the selected chart bar interval.
        var extra = []
        if (root.selectionStartMs >= 0
                && root.selectionEndMs > root.selectionStartMs) {
            extra = [
                "--select-start-ms", String(Math.round(root.selectionStartMs)),
                "--select-end-ms", String(Math.round(root.selectionEndMs))
            ]
        }
        var refreshScript = 'bin="$1"; cfg="$2"; marker="$3"; '
            + 'mock="$4"; view="$5"; anchor="$6"; shift 6; '
            + 'if [ -f "$marker" ]; then '
            + 'exec /bin/sh "$mock" report --config "$cfg" '
            + '--view "$view" --anchor "$anchor" "$@"; '
            + 'else exec "$bin" report --config "$cfg" '
            + '--view "$view" --anchor "$anchor" "$@"; fi'
        proc.command = [
            "/bin/bash", "-c", refreshScript,
            "bitacora", root.binPath, root.configPath, root.mockPath,
            root.mockScript, root.view, root.anchor
        ].concat(extra)
        proc.running = true
    }

    onPanelOpenChanged: if (panelOpen) refresh()

    Timer {
        id: refreshTimer
        interval: root.panelOpen ? 15000 : 60000
        repeat: true
        running: true
        triggeredOnStart: true
        onTriggered: root.refresh()
    }

    Process {
        id: categoryProc
        running: false
        command: []
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.categoriesStdout = String(text || "")
        }
        stderr: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.categoriesStderr = String(text || "")
        }
        onExited: function (exitCode) {
            var saving = root.categoriesSaving
            root.categoriesLoading = false
            root.categoriesSaving = false
            if (exitCode === 0) {
                try {
                    var parsed = JSON.parse(root.categoriesStdout)
                    if (parsed && typeof parsed === "object") {
                        root.awSettings = parsed
                        root.categoriesError = ""
                        if (saving) root.categoriesSaved()
                        else root.categoriesLoaded()
                    } else {
                        root.categoriesError = "invalid settings response"
                    }
                } catch (e) {
                    root.categoriesError = "invalid settings response"
                }
            } else {
                var msg = root.categoriesStderr.trim()
                root.categoriesError = msg.length > 0
                    ? msg
                    : "bitacora categories exited with " + exitCode
            }
        }
    }

    Process {
        id: proc
        running: false
        command: []
        stdout: StdioCollector {
            id: stdoutCollector
            waitForEnd: true
            onStreamFinished: root.stdoutText = String(text || "")
        }
        stderr: StdioCollector {
            id: stderrCollector
            waitForEnd: true
            onStreamFinished: root.stderrText = String(text || "")
        }
        onExited: function (exitCode) {
            root.loading = false
            if (exitCode === 0) {
                try {
                    var parsed = JSON.parse(root.stdoutText)
                    if (parsed && typeof parsed === "object") {
                        root.report = parsed
                        root.error = ""
                        root.lastUpdated = Date.now()
                    } else {
                        root.error = "invalid report"
                    }
                } catch (e) {
                    root.error = "invalid report"
                }
            } else {
                var msg = root.stderrText.trim()
                root.error = msg.length > 0
                    ? msg
                    : "bitacora exited with " + exitCode
            }
            if (root.pendingRefresh) {
                root.pendingRefresh = false
                root.refresh()
            }
        }
    }
}
