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
    palette.window: Theme.surface
    palette.windowText: Theme.text
    palette.text: Theme.text
    palette.base: Theme.background
    palette.button: Theme.key
    palette.buttonText: Theme.text
    palette.highlight: Theme.accent
    palette.highlightedText: Theme.accentText
    palette.toolTipBase: Theme.raised
    palette.toolTipText: Theme.text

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

    Binding {
        target: Theme
        property: "defaultTheme"
        value: window.v.appearance === "default"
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
            enabled: !window.v.pending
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

        Rectangle {
            id: notification
            readonly property var edit: window.v.undo
            readonly property int number: edit ? edit.number : 0
            onNumberChanged: if (number) expiry.restart()
            Timer { id: expiry; interval: 7000 }
            visible: !!edit && (expiry.running || hover.hovered)
            HoverHandler { id: hover }
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: Theme.statusBarHeight + Theme.spaceLg
            width: Math.min(parent.width - 40, message.implicitWidth + undoButton.width + 48)
            height: undoButton.height + Theme.spaceMd
            radius: Theme.radiusControl
            color: Theme.raised
            border.color: Theme.lineStrong
            Text {
                id: message
                anchors.left: parent.left
                anchors.right: undoButton.left
                anchors.margins: Theme.spaceLg
                anchors.verticalCenter: parent.verticalCenter
                text: notification.edit?.label || ""
                textFormat: Text.PlainText
                elide: Text.ElideMiddle
                color: Theme.text
                font.pixelSize: Theme.textBody
            }
            CapButton {
                id: undoButton
                anchors.right: parent.right
                anchors.rightMargin: Theme.spaceSm
                anchors.verticalCenter: parent.verticalCenter
                variant: "primary"
                text: "Undo"
                onClicked: backend.send("undoBinding", "")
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

        // Keep the prompt in the page so it uses the device editor's palette.
        FocusScope {
            id: prompt
            anchors.fill: parent
            visible: window.v.pending
            onVisibleChanged: if (visible) cancel.forceActiveFocus()
            Keys.onEscapePressed: if (!window.v.saving) backend.send("resolvePending", '"cancel"')
            Rectangle {
                anchors.fill: parent
                color: "#80000000"
                MouseArea {
                    anchors.fill: parent
                    acceptedButtons: Qt.AllButtons
                    onWheel: event => event.accepted = true
                }
            }
            Rectangle {
                anchors.centerIn: parent
                width: 390
                height: question.implicitHeight + 2 * Theme.spaceXl
                radius: Theme.radiusControl
                color: Theme.surface
                border.color: Theme.lineStrong
                ColumnLayout {
                    id: question
                    anchors.centerIn: parent
                    width: parent.width - 2 * Theme.spaceXl
                    spacing: Theme.spaceMd
                    Text {
                        text: window.v.saving ? "Applying performance settings…" : "Apply performance changes?"
                        font.pixelSize: Theme.textTitle
                        color: Theme.text
                    }
                    Text {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: "Your DPI or polling rate edits haven’t been applied to the current profile."
                        color: Theme.textDim
                        font.pixelSize: Theme.textBody
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        enabled: !window.v.saving
                        spacing: Theme.spaceSm
                        CapButton {
                            id: cancel
                            text: "Cancel"
                            onClicked: backend.send("resolvePending", '"cancel"')
                            KeyNavigation.backtab: apply
                        }
                        Item { Layout.fillWidth: true }
                        CapButton {
                            text: "Discard"
                            variant: "danger"
                            onClicked: backend.send("resolvePending", '"discard"')
                        }
                        CapButton {
                            id: apply
                            variant: "primary"
                            text: "Apply"
                            enabled: window.v.status.live
                            onClicked: backend.send("resolvePending", '"apply"')
                            KeyNavigation.tab: cancel
                        }
                    }
                }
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
