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

    property var report: null
    property bool loading: false
    property string error: ""
    property string stdoutText: ""
    property string stderrText: ""
    property double lastUpdated: 0

    readonly property bool ready: report !== null
    readonly property bool available: !!report && report.available === true
    readonly property var today: report && report.today ? report.today : null
    readonly property var week: report && report.week ? report.week : null
    readonly property var current: report && report.current ? report.current : null
    readonly property double todaySeconds: today ? Number(today.total_seconds || 0) : 0

    function refresh() {
        if (proc.running)
            return
        root.loading = true
        root.stdoutText = ""
        root.stderrText = ""
        // Go through /bin/sh so a missing binary exits with a normal error
        // instead of leaving QML's Process stuck in loading.
        proc.command = [
            "/bin/sh", "-c", "exec \"$1\" report --config \"$2\"",
            "bitacora", root.binPath, root.configPath
        ]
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
        }
    }
}
