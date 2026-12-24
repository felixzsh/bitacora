import QtQuick
import Quickshell
import Quickshell.Io

// Shared service for the Focustime plugin: runs `focustime report` on a timer,
// keeps the parsed JSON and exposes it to the bar widget.
Item {
    id: root

    // Injected by omarchy-shell.
    property var shell: null

    // Set by the bar widget so the report refreshes faster while the panel
    // is open.
    property bool panelOpen: false

    readonly property string home: Quickshell.env("HOME")
    readonly property string pluginDir: {
        var url = String(Qt.resolvedUrl("."))
        if (url.indexOf("file://") === 0)
            url = url.slice(7)
        if (url.length > 1 && url.charAt(url.length - 1) === "/")
            url = url.slice(0, -1)
        if (url.charAt(0) !== "/")
            return root.home + "/.config/omarchy/plugins/felixzsh.focustime"
        return url
    }
    readonly property string binPath: {
        var custom = Quickshell.env("FOCUSTIME_BIN")
        return custom && custom.length > 0
            ? custom
            : root.home + "/.local/bin/focustime"
    }
    readonly property string configPath: {
        var custom = Quickshell.env("FOCUSTIME_CONFIG")
        return custom && custom.length > 0
            ? custom
            : root.home + "/.config/focustime/config.toml"
    }
    // Written by dev/mock.sh on local installs; read on every refresh.
    readonly property string mockPath: root.home
        + "/.config/focustime/mock-report.json"
    readonly property string mockScript: {
        var url = String(Qt.resolvedUrl("tests/mock-report.sh"))
        return url.indexOf("file://") === 0 ? url.slice(7) : url
    }

    // Chart selection and navigation, owned by the panel controls.
    property string view: "day"
    property string anchor: ""
    property double selectionStartMs: -1
    property double selectionEndMs: -1
    property int planSessionId: -1
    property bool pendingRefresh: false

    property var report: null
    property bool planBusy: false
    property bool loading: false
    property string error: ""
    property string stdoutText: ""
    property string stderrText: ""
    property double lastUpdated: 0

    // Lazy self-install: on load the service checks that the watcher binary
    // matches the plugin version (skipping mock, custom and source modes),
    // and otherwise runs install.sh with a bounded number of retries.
    property string setupState: "checking"
    property string setupError: ""
    property int setupAttempts: 0
    readonly property int maxSetupAttempts: 3
    readonly property bool setupRunning: setupState === "checking"
        || setupState === "installing"
    property string probeStdout: ""
    property string probeStderr: ""
    property string installStdout: ""
    property string installStderr: ""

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
        if (next !== "plan" && next !== "day"
                && next !== "week" && next !== "month")
            return
        if (root.view === next)
            return
        root.view = next
        root.selectionStartMs = -1
        root.selectionEndMs = -1
        if (next === "plan")
            root.planSessionId = -1
        root.refresh()
    }

    function planSelect(sessionId) {
        var id = Number(sessionId)
        if (!(id > 0) || root.view !== "plan")
            return
        if (root.planSessionId === id)
            return
        root.planSessionId = id
        root.selectionStartMs = -1
        root.selectionEndMs = -1
        root.refresh()
    }

    function syncPlanView(report) {
        if (root.view !== "plan")
            return
        var plan = report && report.plan ? report.plan : null
        var selected = plan && plan.selected ? plan.selected : null
        if (!selected) {
            root.planSessionId = -1
            return
        }
        root.planSessionId = Number(selected.id || -1)
        if (selected.started_ms) {
            var d = new Date(Number(selected.started_ms))
            if (!isNaN(d.getTime())) {
                var nextAnchor = root.dateKey(d)
                if (nextAnchor !== root.anchor) {
                    root.anchor = nextAnchor
                    root.pendingRefresh = true
                }
            }
        }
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

    function checkSetup() {
        if (probe.running || installProc.running)
            return
        root.setupState = "checking"
        root.setupError = ""
        root.probeStdout = ""
        root.probeStderr = ""
        var script = [
            'plugin="$1"; bin="$2"; marker="$3"',
            'if [ -f "$marker" ]; then echo mock; exit 0; fi',
            'if [ -n "${FOCUSTIME_BIN:-}" ]; then echo custom; exit 0; fi',
            'if [ "${FOCUSTIME_FROM_SOURCE:-}" = 1 ]; then echo source; exit 0; fi',
            'ver=$(sed -n \'s/.*"version"[[:space:]]*:[[:space:]]*'
            + '"\\([^"]*\\)".*/\\1/p\' "$plugin/manifest.json" | head -n1)',
            'if [ -z "$ver" ]; then echo "cannot read plugin version"; exit 2; fi',
            'out=$("$bin" version 2>/dev/null || true)',
            'if [ "$out" = "focustime $ver" ]; then echo ready; exit 0; fi',
            'echo "need-install"; exit 1'
        ].join('; ')
        probe.command = ["/bin/bash", "-c", script, "focustime-setup",
            root.pluginDir, root.binPath, root.mockPath]
        probe.running = true
    }

    function startInstall() {
        if (installProc.running || probe.running)
            return
        if (root.setupAttempts >= root.maxSetupAttempts) {
            root.setupState = "failed"
            if (!root.setupError)
                root.setupError = "setup attempts exhausted"
            return
        }
        root.setupAttempts += 1
        root.setupState = "installing"
        root.installStdout = ""
        root.installStderr = ""
        installProc.command = ["/bin/bash", root.pluginDir + "/install.sh"]
        installProc.running = true
    }

    function retrySetup() {
        if (probe.running || installProc.running)
            return
        retryTimer.stop()
        root.setupAttempts = 0
        root.setupError = ""
        root.checkSetup()
    }

    function planNext() {
        if (root.planBusy || root.setupState !== "ready")
            return
        root.planBusy = true
        planProc.command = ["/bin/bash", "-c",
            'bin="$1"; cfg="$2"; exec "$bin" plan next --config "$cfg"',
            "focustime-plan", root.binPath, root.configPath]
        planProc.running = true
    }

    function refresh() {
        if (root.setupState !== "ready") {
            if (root.setupRunning)
                root.pendingRefresh = true
            return
        }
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
        if (root.view === "plan" && root.planSessionId > 0)
            extra.push("--plan-session", String(root.planSessionId))
        if (root.selectionStartMs >= 0
                && root.selectionEndMs > root.selectionStartMs) {
            extra = extra.concat([
                "--select-start-ms", String(Math.round(root.selectionStartMs)),
                "--select-end-ms", String(Math.round(root.selectionEndMs))
            ])
        }
        var backendView = root.view === "plan" ? "day" : root.view
        var refreshScript = 'bin="$1"; cfg="$2"; marker="$3"; '
            + 'mock="$4"; view="$5"; anchor="$6"; shift 6; '
            + 'if [ -f "$marker" ]; then '
            + 'exec /bin/sh "$mock" report --config "$cfg" '
            + '--view "$view" --anchor "$anchor" "$@"; '
            + 'else exec "$bin" report --config "$cfg" '
            + '--view "$view" --anchor "$anchor" "$@"; fi'
        proc.command = [
            "/bin/bash", "-c", refreshScript,
            "focustime", root.binPath, root.configPath, root.mockPath,
            root.mockScript, backendView, root.anchor
        ].concat(extra)
        proc.running = true
    }

    onPanelOpenChanged: if (panelOpen) refresh()
    Component.onCompleted: root.checkSetup()

    Timer {
        id: refreshTimer
        interval: root.panelOpen ? 15000 : 60000
        repeat: true
        running: true
        onTriggered: root.refresh()
    }

    Timer {
        id: retryTimer
        interval: 20000
        repeat: false
        onTriggered: root.startInstall()
    }

    Process {
        id: probe
        running: false
        command: []
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.probeStdout = String(text || "")
        }
        stderr: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.probeStderr = String(text || "")
        }
        onExited: function (exitCode) {
            if (exitCode === 0) {
                root.setupState = "ready"
                root.setupError = ""
                root.pendingRefresh = false
                root.refresh()
                return
            }
            if (exitCode === 2) {
                root.setupState = "failed"
                root.setupError = root.probeStdout.trim()
                    || "could not read plugin manifest"
                return
            }
            root.startInstall()
        }
    }

    Process {
        id: installProc
        running: false
        command: []
        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.installStdout = String(text || "")
        }
        stderr: StdioCollector {
            waitForEnd: true
            onStreamFinished: root.installStderr = String(text || "")
        }
        onExited: function (exitCode) {
            if (exitCode === 0) {
                root.setupState = "ready"
                root.setupError = ""
                root.pendingRefresh = false
                root.refresh()
                return
            }
            var lines = root.installStderr.trim().split("\n")
            root.setupError = lines[lines.length - 1]
                || ("install.sh exited with " + exitCode)
            if (root.setupAttempts < root.maxSetupAttempts) {
                retryTimer.restart()
            } else {
                root.setupState = "failed"
            }
        }
    }

    Process {
        id: planProc
        running: false
        command: []
        stdout: StdioCollector { waitForEnd: true }
        stderr: StdioCollector { waitForEnd: true }
        onExited: function (exitCode) {
            root.planBusy = false
            root.refresh()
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
                        root.syncPlanView(parsed)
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
                    : "focustime exited with " + exitCode
            }
            if (root.pendingRefresh) {
                root.pendingRefresh = false
                root.refresh()
            }
        }
    }
}
