import QtQuick
import QtQuick.Layouts
import QtQuick.Dialogs

// The lighting of the shown device, or of one of its zones: the effect, its
// brightness, and its colour.
Card {
    id: tab
    required property var v
    required property var backend
    readonly property var l: v.lighting

    Text {
        visible: tab.l.footer !== null
        anchors.centerIn: parent
        width: parent.width - 2 * Theme.spaceXl
        horizontalAlignment: Text.AlignHCenter
        text: tab.l.footer !== null ? tab.l.footer : ""
        color: Theme.textDim
        font.pixelSize: Theme.textBody
        wrapMode: Text.WordWrap
    }

    ColumnLayout {
        visible: tab.l.footer === null && tab.l.editable
        anchors.fill: parent
        anchors.margins: Theme.spaceXl
        spacing: Theme.spaceMd

        ColumnLayout {
            visible: tab.l.zones.length > 0
            spacing: Theme.spaceSm
            SectionLabel {
                text: "Zone"
            }
            Row {
                spacing: Theme.spaceXs
                Repeater {
                    model: tab.l.zones
                    delegate: CapButton {
                        required property var modelData
                        variant: modelData.selected ? "selected" : "quiet"
                        text: modelData.label
                        onClicked: tab.backend.send("zone", JSON.stringify(modelData.id))
                    }
                }
            }
        }

        SectionLabel {
            text: "Effect"
        }
        GridLayout {
            Layout.fillWidth: true
            columns: tab.l.columns
            columnSpacing: Theme.spaceSm
            rowSpacing: Theme.spaceSm
            Repeater {
                model: tab.l.effects
                delegate: CapButton {
                    id: card
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    variant: modelData.selected ? "selected" : "quiet"
                    hPad: Theme.spaceSm
                    vPad: Theme.spaceSm
                    onClicked: tab.backend.send("effect", JSON.stringify(modelData.id))
                    contentItem: Column {
                        spacing: Theme.spaceSm
                        Rectangle {
                            width: card.availableWidth
                            height: Theme.effectSwatchHeight
                            radius: Theme.radiusControl
                            color: card.modelData.preview
                            border.color: Theme.lineStrong
                            border.width: 1
                        }
                        Text {
                            width: card.availableWidth
                            horizontalAlignment: Text.AlignHCenter
                            text: card.modelData.label
                            color: Theme.text
                            font.pixelSize: Theme.textSmall
                        }
                    }
                }
            }
        }

        SectionLabel {
            text: tab.l.brightnessLabel
        }
        ThemedSlider {
            Layout.fillWidth: true
            from: 0
            to: 100
            stepSize: 1
            value: tab.l.brightness
            onMoved: tab.backend.send("brightness", JSON.stringify(Math.round(value)))
        }

        ColumnLayout {
            visible: tab.l.showColor
            Layout.fillWidth: true
            spacing: Theme.spaceSm
            SectionLabel {
                text: "Colour"
            }
            Row {
                spacing: Theme.spaceSm
                Repeater {
                    model: tab.l.presets
                    delegate: CapButton {
                        required property var modelData
                        required property int index
                        variant: "quiet"
                        hPad: 0
                        vPad: 0
                        onClicked: tab.backend.send("preset", JSON.stringify(index))
                        contentItem: Swatch {
                            size: Theme.presetSwatchSize
                            color: modelData
                        }
                    }
                }
            }
            // Any other colour: the system's colour dialog.
            RowLayout {
                spacing: Theme.spaceSm
                Swatch {
                    size: Theme.presetSwatchSize
                    color: tab.l.hex
                }
                Text {
                    text: tab.l.hex.toUpperCase()
                    color: Theme.textDim
                    font.pixelSize: Theme.textSmall
                    font.family: "monospace"
                }
                CapButton {
                    variant: "quiet"
                    text: "Choose\u2026"
                    onClicked: {
                        picker.selectedColor = tab.l.hex
                        picker.open()
                    }
                }
            }
        }

        Item {
            Layout.fillHeight: true
        }
    }

    ColorDialog {
        id: picker
        title: "Lighting colour"
        onAccepted: tab.backend.send("rgb", JSON.stringify([
            Math.round(selectedColor.r * 255),
            Math.round(selectedColor.g * 255),
            Math.round(selectedColor.b * 255)]))
    }
}
