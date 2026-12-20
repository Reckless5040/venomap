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
                // A count, not the list: the view is rebuilt from JSON on every change, and
                // a new list would make the Repeater rebuild every row, taking the focus
                // out of the box being typed in. Each row reads its own entry instead.
                model: tab.p ? tab.p.stages.length : 0
                delegate: RowLayout {
                    id: stage
                    required property int index
                    readonly property var modelData: (tab.p && tab.p.stages[index]) || ({})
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

        // Edits stay here until applied, so a half-typed DPI never reaches
        // the mouse.
        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.spaceSm
            Text {
                Layout.fillWidth: true
                text: tab.p && tab.p.unapplied ? "Changes not applied yet" : ""
                color: Theme.textDim
                font.pixelSize: Theme.textSmall
            }
            CapButton {
                variant: "quiet"
                text: "Discard"
                enabled: tab.p !== null && tab.p.unapplied
                onClicked: tab.backend.send("performanceDiscard", "")
            }
            CapButton {
                variant: "primary"
                text: "Apply"
                enabled: tab.p !== null && tab.p.unapplied
                onClicked: tab.backend.send("performanceApply", "")
            }
        }
    }
}
