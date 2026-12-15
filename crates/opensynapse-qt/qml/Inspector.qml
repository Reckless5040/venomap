import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

// The mapping panel: what the selected key sends, and every way to change
// it. With no key selected it says how to start, and any setup the game
// needs first.
Rectangle {
    id: inspector
    required property var v
    required property var backend
    readonly property var i: v.inspector
    color: Theme.surface
    implicitWidth: Theme.inspectorWidth

    // No key selected.
    Column {
        visible: inspector.i.empty
        anchors.centerIn: parent
        width: parent.width - 2 * Theme.spaceLg
        spacing: Theme.spaceSm
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: "No key selected"
            color: Theme.textDim
            font.pixelSize: Theme.textHeading
        }
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: "Click a key on the pad to change what it sends."
            color: Theme.textFaint
            font.pixelSize: Theme.textBody
            wrapMode: Text.WordWrap
        }
        Column {
            visible: inspector.i.empty && inspector.i.setupNote !== null && inspector.i.setupNote !== undefined
            width: parent.width
            topPadding: Theme.spaceLg
            bottomPadding: Theme.spaceLg
            spacing: Theme.spaceXs
            SectionLabel {
                anchors.horizontalCenter: parent.horizontalCenter
                text: "Set up in the game"
            }
            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: inspector.i.setupNote || ""
                color: Theme.textDim
                font.pixelSize: Theme.textSmall
                wrapMode: Text.WordWrap
            }
        }
    }

    // A key selected.
    ColumnLayout {
        visible: !inspector.i.empty
        anchors.fill: parent
        anchors.margins: Theme.spaceLg
        spacing: Theme.spaceMd

        ScrollView {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            clip: true

            ColumnLayout {
                width: scroll.availableWidth
                spacing: Theme.spaceMd

                RowLayout {
                    spacing: Theme.spaceSm
                    Text {
                        text: inspector.i.title || ""
                        color: Theme.text
                        font.pixelSize: Theme.textTitle
                        Layout.alignment: Qt.AlignBottom
                    }
                    Text {
                        text: inspector.i.position || ""
                        color: Theme.textFaint
                        font.pixelSize: Theme.textSmall
                        Layout.alignment: Qt.AlignBottom
                        Layout.bottomMargin: 1
                    }
                }

                // What the key sends now.
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: readout.implicitHeight + 2 * Theme.spaceLg
                    color: Theme.raised
                    radius: Theme.radiusControl
                    border.color: Theme.line
                    border.width: 1
                    Column {
                        id: readout
                        anchors.centerIn: parent
                        width: parent.width - 2 * Theme.spaceLg
                        spacing: Theme.spaceXs
                        SectionLabel {
                            anchors.horizontalCenter: parent.horizontalCenter
                            text: "Sends"
                        }
                        Text {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            text: inspector.i.readout || ""
                            color: Theme.text
                            font.pixelSize: Theme.bindValueText
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                CapButton {
                    Layout.fillWidth: true
                    variant: "primary"
                    text: inspector.i.recordLabel || ""
                    fontSize: Theme.textBody
                    hPad: Theme.spaceSm
                    vPad: Theme.spaceSm
                    onClicked: inspector.backend.send(inspector.i.recording ? "stopRecord" : "record", "")
                }

                // Type a combo: the key pressed here becomes the binding.
                TextBox {
                    id: combo
                    Layout.fillWidth: true
                    placeholderText: "Type a combo"
                    text: inspector.i.combo || ""
                    Keys.onPressed: (event) => {
                        inspector.backend.key(event.key, event.modifiers, "combo")
                        event.accepted = true
                    }
                    onActiveFocusChanged: inspector.backend.send("comboFocus", JSON.stringify(activeFocus))
                }

                // Hold to repeat.
                RowLayout {
                    Layout.fillWidth: true
                    Text {
                        Layout.fillWidth: true
                        text: "Hold to repeat"
                        color: inspector.i.hold && inspector.i.hold.enabled ? Theme.text : Theme.textFaint
                        font.pixelSize: Theme.textBody
                    }
                    CapButton {
                        variant: "quiet"
                        hPad: 0
                        vPad: 0
                        enabled: inspector.i.hold !== undefined && inspector.i.hold.enabled
                        onClicked: inspector.backend.send("holdRepeat", JSON.stringify(!inspector.i.hold.on))
                        contentItem: Rectangle {
                            implicitWidth: Theme.switchWidth
                            implicitHeight: Theme.switchHeight
                            radius: height / 2
                            color: inspector.i.hold && inspector.i.hold.on ? Theme.accent : Theme.raised
                        }
                    }
                }

                ColumnLayout {
                    spacing: Theme.spaceSm
                    SectionLabel {
                        text: "Held keys"
                    }
                    Row {
                        spacing: Theme.spaceXs
                        Repeater {
                            model: inspector.i.heldKeys || []
                            delegate: CapButton {
                                required property var modelData
                                variant: "chip"
                                text: modelData.label
                                onClicked: inspector.backend.send("heldKey", JSON.stringify(modelData.index))
                            }
                        }
                    }
                }

                ColumnLayout {
                    spacing: Theme.spaceSm
                    SectionLabel {
                        text: "Mouse"
                    }
                    Repeater {
                        model: inspector.i.mouseRows || []
                        delegate: Row {
                            required property var modelData
                            spacing: Theme.spaceXs
                            Repeater {
                                model: parent.modelData
                                delegate: CapButton {
                                    required property var modelData
                                    variant: "chip"
                                    text: modelData.label
                                    onClicked: inspector.backend.send("mouse", JSON.stringify(modelData.index))
                                }
                            }
                        }
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: Theme.spaceSm
                    SectionLabel {
                        text: "Switch profile"
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Theme.spaceXs
                        CapButton {
                            variant: "chip"
                            text: "Next profile"
                            onClicked: inspector.backend.send("nextProfile", "")
                        }
                        Picker {
                            Layout.fillWidth: true
                            placeholder: "Jump to…"
                            model: (inspector.i.switchChoices || []).map(c => ({ label: c.name, value: c.id }))
                            currentIndex: (inspector.i.switchChoices || []).findIndex(c => c.id === inspector.i.switchSelected)
                            onActivated: (index) => inspector.backend.send("switchTo", JSON.stringify(inspector.i.switchChoices[index].id))
                        }
                    }
                }

                // DPI actions, on a device that has DPI.
                ColumnLayout {
                    visible: inspector.i.dpi !== null && inspector.i.dpi !== undefined
                    Layout.fillWidth: true
                    spacing: Theme.spaceSm
                    SectionLabel {
                        text: "DPI"
                    }
                    Row {
                        spacing: Theme.spaceXs
                        CapButton {
                            variant: "chip"
                            text: "DPI up"
                            onClicked: inspector.backend.send("dpiAction", JSON.stringify("up"))
                        }
                        CapButton {
                            variant: "chip"
                            text: "DPI down"
                            onClicked: inspector.backend.send("dpiAction", JSON.stringify("down"))
                        }
                        CapButton {
                            variant: "chip"
                            text: "DPI cycle"
                            onClicked: inspector.backend.send("dpiAction", JSON.stringify("cycle"))
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Theme.spaceSm
                        Text {
                            text: "Clutch"
                            color: Theme.text
                            font.pixelSize: Theme.textSmall
                        }
                        TextBox {
                            Layout.fillWidth: true
                            fontSize: Theme.textSmall
                            placeholderText: "Clutch DPI, e.g. 400"
                            text: inspector.i.dpi ? inspector.i.dpi.clutch : ""
                            onTextEdited: inspector.backend.send("clutch", JSON.stringify(text))
                        }
                    }
                }

                // The scroll wheel's mode, on a device whose wheel has modes.
                ColumnLayout {
                    visible: inspector.i.scrollMode === true
                    Layout.fillWidth: true
                    spacing: Theme.spaceSm
                    SectionLabel {
                        text: "Scroll wheel"
                    }
                    CapButton {
                        variant: "chip"
                        text: "Scroll mode toggle"
                        onClicked: inspector.backend.send("scrollModeToggle", "null")
                    }
                    Text {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: "Switches the wheel between tactile and free spin."
                        color: Theme.textDim
                        font.pixelSize: Theme.textSmall
                    }
                }

                // The thumbstick: how it is read, and how far it is turned.
                ColumnLayout {
                    visible: inspector.i.stick !== null && inspector.i.stick !== undefined
                    Layout.fillWidth: true
                    spacing: Theme.spaceSm
                    SectionLabel {
                        text: "Thumbstick"
                    }
                    Picker {
                        Layout.fillWidth: true
                        model: inspector.i.stick ? inspector.i.stick.modes.map(m => ({ label: m.label, value: m.id })) : []
                        currentIndex: inspector.i.stick ? inspector.i.stick.modes.findIndex(m => m.id === inspector.i.stick.mode) : -1
                        onActivated: (index) => inspector.backend.send("stickMode", JSON.stringify(inspector.i.stick.modes[index].id))
                    }
                    Text {
                        visible: inspector.i.stick ? inspector.i.stick.analogHint : false
                        Layout.fillWidth: true
                        text: "Games see a controller stick. Bound directions are ignored."
                        color: Theme.textDim
                        font.pixelSize: Theme.textSmall
                        wrapMode: Text.WordWrap
                    }
                    SectionLabel {
                        text: "Rotation (all profiles)"
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Theme.spaceSm
                        ThemedSlider {
                            Layout.fillWidth: true
                            from: inspector.i.stick ? -inspector.i.stick.rotationMax : -180
                            to: inspector.i.stick ? inspector.i.stick.rotationMax : 180
                            stepSize: inspector.i.stick ? inspector.i.stick.rotationStep : 1
                            value: inspector.i.stick ? inspector.i.stick.rotation : 0
                            onMoved: inspector.backend.send("stickRotation", JSON.stringify(Math.round(value)))
                            onPressedChanged: if (!pressed) inspector.backend.send("stickRotationReleased", "")
                        }
                        Text {
                            text: (inspector.i.stick ? inspector.i.stick.rotation : 0) + "°"
                            color: Theme.text
                            font.pixelSize: Theme.textSmall
                        }
                    }
                }

                // A macro's steps.
                ColumnLayout {
                    visible: inspector.i.macro !== null && inspector.i.macro !== undefined
                    Layout.fillWidth: true
                    spacing: Theme.spaceSm
                    SectionLabel {
                        text: "Macro"
                    }
                    Repeater {
                        // A count, not the list, so typing a delay does not
                        // rebuild the rows and drop the focus (see
                        // PerformanceTab.qml).
                        model: (inspector.i.macro || []).length
                        delegate: RowLayout {
                            id: step
                            required property int index
                            readonly property var modelData: (inspector.i.macro || [])[index] || ({})
                            Layout.fillWidth: true
                            spacing: Theme.spaceSm
                            Text {
                                Layout.fillWidth: true
                                text: step.modelData.label
                                color: Theme.text
                                font.pixelSize: Theme.textSmall
                            }
                            TextBox {
                                id: delayBox
                                Layout.preferredWidth: Theme.menuWidth / 3
                                fontSize: Theme.textSmall
                                placeholderText: "ms"
                                // The delay shown is the one parsed and capped,
                                // so while typing the box keeps what is typed
                                // (a cleared box would snap back); it shows the
                                // stored delay again when it loses the focus.
                                Binding on text {
                                    value: step.modelData.delay
                                    when: !delayBox.activeFocus
                                    restoreMode: Binding.RestoreNone
                                }
                                onTextEdited: inspector.backend.send("macroDelay", JSON.stringify([step.index, text]))
                            }
                            CapButton {
                                variant: "danger"
                                text: "×"
                                fontSize: 16
                                hPad: 10
                                vPad: 5
                                onClicked: inspector.backend.send("deleteMacroStep", JSON.stringify(step.index))
                            }
                        }
                    }
                    CapButton {
                        variant: "quiet"
                        text: "Add step"
                        hPad: 10
                        vPad: 5
                        onClicked: inspector.backend.send("addMacroStep", "")
                    }
                }

                Text {
                    visible: inspector.i.automation === true
                    Layout.fillWidth: true
                    text: "Many games ban more than one action per key press. Check the game's rules before using this in play."
                    color: Theme.danger
                    font.pixelSize: Theme.textSmall
                    wrapMode: Text.WordWrap
                }
            }
        }

        CapButton {
            Layout.fillWidth: true
            variant: "danger"
            text: "Clear this binding"
            hPad: Theme.spaceSm
            vPad: Theme.spaceSm
            onClicked: inspector.backend.send("clearBinding", "")
        }
    }
}
