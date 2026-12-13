import QtQuick
import QtQuick.Layouts

// DPI stages and polling rate, for a device that has them.
Card {
    id: tab
    required property var v
    required property var backend
    readonly property var p: v.performance

    ColumnLayout {
        visible: tab.p !== null
        anchors.fill: parent
        anchors.margins: Theme.spaceXl
        spacing: Theme.spaceLg

        ColumnLayout {
            spacing: Theme.spaceSm
            SectionLabel {
                text: "DPI stages"
            }
            Text {
                Layout.fillWidth: true
                text: "DPI up and down step through these stages. The profile starts on the marked one."
                color: Theme.textFaint
                font.pixelSize: Theme.textSmall
                wrapMode: Text.WordWrap
            }
            Repeater {
                model: tab.p ? tab.p.stages : []
                delegate: RowLayout {
                    id: stage
                    required property var modelData
                    required property int index
                    spacing: Theme.spaceMd
                    Text {
                        Layout.preferredWidth: 20
                        text: stage.modelData.number
                        color: stage.modelData.live ? Theme.accent : Theme.textDim
                        font.pixelSize: Theme.textBody
                    }
                    TextBox {
                        Layout.preferredWidth: 120
                        placeholderText: "DPI"
                        text: stage.modelData.text
                        onTextEdited: tab.backend.send("dpiText", JSON.stringify([stage.index, text]))
                    }
                    CapButton {
                        variant: stage.modelData.active ? "selected" : "quiet"
                        text: stage.modelData.active ? "Starts here" : "Start here"
                        onClicked: if (!stage.modelData.active) tab.backend.send("dpiActive", JSON.stringify(stage.index))
                    }
                    CapButton {
                        visible: tab.p !== null && tab.p.removable
                        variant: "danger"
                        text: "Remove"
                        onClicked: tab.backend.send("dpiRemove", JSON.stringify(stage.index))
                    }
                }
            }
            CapButton {
                visible: tab.p !== null && tab.p.canAdd
                variant: "quiet"
                text: "Add stage"
                onClicked: tab.backend.send("dpiAdd", "")
            }
        }

        Text {
            text: tab.p ? tab.p.now : ""
            color: Theme.textDim
            font.pixelSize: Theme.textSmall
        }

        SectionLabel {
            text: "Polling rate"
        }
        Row {
            spacing: Theme.spaceXs
            Repeater {
                model: tab.p ? tab.p.rates : []
                delegate: CapButton {
                    required property var modelData
                    variant: modelData.selected ? "selected" : "quiet"
                    text: modelData.label
                    onClicked: tab.backend.send("pollRate", JSON.stringify(modelData.hz))
                }
            }
        }

        Item {
            Layout.fillHeight: true
        }
    }
}
