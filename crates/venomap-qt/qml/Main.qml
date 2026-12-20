import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import com.venomap

ApplicationWindow {
    id: window
    title: "Venomap"
    width: Theme.windowWidth
    height: Theme.windowHeight
    minimumWidth: 900
    minimumHeight: 560
    visible: true
    color: Theme.background

    // Set once the app is quitting. Qt 6 quits by closing every window
    // first and gives up if one refuses, so from then on the window must
    // let itself close.
    property bool quitting: false

    function quit() {
        quitting = true
        Qt.quit()
    }

    Backend {
        id: backend
        onWindowCommand: (command) => {
            if (command === "quit") {
                window.quit()
            } else if (command === "hide") {
                window.hide()
            } else if (command === "show") {
                window.show()
                window.raise()
                window.requestActivate()
            }
        }
    }

    // Everything the screens show, worked out in Rust.
    readonly property var v: JSON.parse(backend.view)

    // The desktop's palette, which on Plasma is the KDE colour scheme. Rust
    // works the window's colours out from it, at start and each time the
    // scheme changes, and the theme takes them from the view.
    SystemPalette {
        id: systemPalette
        colorGroup: SystemPalette.Active
        onPaletteChanged: window.sendPalette()
    }

    function sendPalette() {
        backend.send("systemPalette", JSON.stringify({
            "window": systemPalette.window.toString(),
            "windowText": systemPalette.windowText.toString(),
            "highlight": systemPalette.highlight.toString(),
            "highlightedText": systemPalette.highlightedText.toString()
        }))
    }

    Component.onCompleted: sendPalette()

    Binding {
        target: Theme
        property: "colors"
        value: window.v.theme
    }

    // Closing goes through the same path as in the iced window: on Wayland
    // the window process exits, on X11 it hides to the tray.
    onClosing: (close) => {
        if (window.quitting)
            return
        close.accepted = false
        backend.send("closeRequested", "")
    }

    Item {
        id: page
        anchors.fill: parent

        Rectangle {
            anchors.fill: parent
            color: Theme.background
        }

        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            Header {
                Layout.fillWidth: true
                v: window.v
                backend: backend
            }
            Banner {
                Layout.fillWidth: true
                v: window.v
                backend: backend
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 0
                Sidebar {
                    Layout.fillHeight: true
                    Layout.preferredWidth: Theme.profileListWidth
                    v: window.v
                    backend: backend
                }
                CenterPanel {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.margins: Theme.spaceLg
                    v: window.v
                    backend: backend
                }
                Inspector {
                    visible: window.v.showInspector
                    Layout.fillHeight: true
                    Layout.preferredWidth: Theme.inspectorWidth
                    v: window.v
                    backend: backend
                }
            }
            StatusBar {
                Layout.fillWidth: true
                v: window.v
            }
        }

        MenuPopup {
            anchors.fill: parent
            v: window.v
            backend: backend
        }

        // While a key is being recorded, the next key pressed anywhere is it.
        Item {
            id: recorder
            Keys.onPressed: (event) => {
                backend.key(event.key, event.modifiers, "window")
                event.accepted = true
            }
        }

        // So is a turn of the wheel. A mouse's own wheel stays with the
        // system, so only the window sees it. Clicks pass through.
        MouseArea {
            anchors.fill: parent
            visible: window.v.recording === true
            acceptedButtons: Qt.NoButton
            onWheel: (wheel) => {
                wheel.accepted = true
                const way = wheel.inverted ? -1 : 1
                const x = wheel.angleDelta.x * way
                const y = wheel.angleDelta.y * way
                if (x === 0 && y === 0)
                    return
                const scroll = Math.abs(y) >= Math.abs(x) ? (y > 0 ? "up" : "down")
                                                          : (x > 0 ? "left" : "right")
                backend.send("recordScroll", JSON.stringify(scroll))
            }
        }
    }

    onVChanged: if (v.recording && !recorder.activeFocus) recorder.forceActiveFocus()

    // With VENOMAP_QT_GRAB set, take the steps in VENOMAP_QT_STEPS
    // (a JSON list of [request, value] pairs), save a picture, and quit.
    Timer {
        id: grab
        property var steps: []
        property int next: 0
        interval: 300
        repeat: true
        running: backend.grabPath() !== ""
        Component.onCompleted: steps = JSON.parse(backend.grabSteps() || "[]")
        onTriggered: {
            if (next < steps.length) {
                const step = steps[next++]
                backend.send(step[0], step.length > 1 ? JSON.stringify(step[1]) : "")
                return
            }
            stop()
            page.grabToImage(function (result) {
                result.saveToFile(backend.grabPath())
                window.quit()
            })
        }
    }
}
