import QtCore
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts

Rectangle {
    id: sidebar
    required property var v
    required property var backend
    color: Theme.surface
    implicitWidth: Theme.profileListWidth

    Dialog {
        id: confirm
        parent: Overlay.overlay
        anchors.centerIn: parent
        modal: true
        property string target
        property string operation
        property string profileName
        title: operation === "revert" ? "Restore defaults?" : "Delete profile?"
        standardButtons: Dialog.Cancel | Dialog.Ok
        onOpened: standardButton(Dialog.Ok).text = operation === "revert" ? "Restore" : "Delete"
        contentItem: Label {
            textFormat: Text.PlainText
            text: confirm.operation === "revert"
                ? "Replace all edits to “" + confirm.profileName + "” with the shipped settings?"
                : "Permanently delete “" + confirm.profileName + "”?"
            wrapMode: Text.Wrap
        }
        width: 370
        onAccepted: {
            if (operation === "deleteProfile" || sidebar.v.sidebar.rows.some(r => r.id === target && r.active))
                sidebar.backend.send(operation, JSON.stringify(target))
        }
    }

    function ask(row, operation) {
        confirm.target = row.id
        confirm.profileName = row.name
        confirm.operation = operation
        confirm.open()
    }

    // A file dialog's choice as a local path.
    function localPath(url) {
        return decodeURIComponent(url.toString().replace(/^file:\/\//, ""))
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Theme.spaceMd
        spacing: Theme.spaceSm

        SectionLabel {
            text: "Profiles"
        }
        Text {
            text: "Select to activate"
            color: Theme.textDim
            font.pixelSize: Theme.textSmall
        }

        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            clip: true

            ColumnLayout {
                width: parent.width
                spacing: Theme.spaceXxs

                Repeater {
                    // A count, not the list, so typing a new name does not
                    // rebuild the rows (see PerformanceTab.qml).
                    model: sidebar.v.sidebar.rows.length
                    delegate: ColumnLayout {
                        id: entry
                        required property int index
                        readonly property var modelData: sidebar.v.sidebar.rows[index] || ({ "renaming": null })
                        Layout.fillWidth: true
                        spacing: Theme.spaceXxs

                        // The row being renamed is the name box itself.
                        RowLayout {
                            visible: entry.modelData.renaming !== null
                            Layout.fillWidth: true
                            spacing: Theme.spaceXxs
                            TextBox {
                                Layout.fillWidth: true
                                placeholderText: "Profile name"
                                text: entry.modelData.renaming !== null ? entry.modelData.renaming : ""
                                onVisibleChanged: if (visible) forceActiveFocus()
                                Component.onCompleted: if (visible) forceActiveFocus()
                                onTextEdited: sidebar.backend.send("renameChanged", JSON.stringify(text))
                                onAccepted: sidebar.backend.send("submitRename", "")
                                Keys.onEscapePressed: sidebar.backend.send("cancelRename", "")
                            }
                            CapButton {
                                variant: "danger"
                                text: "×"
                                fontSize: Theme.textBody
                                hPad: Theme.spaceSm
                                vPad: Theme.spaceXxs
                                onClicked: sidebar.backend.send("cancelRename", "")
                            }
                        }

                        RowLayout {
                            visible: entry.modelData.renaming === null
                            Layout.fillWidth: true
                            spacing: Theme.spaceXxs
                            CapButton {
                                id: select
                                Layout.fillWidth: true
                                variant: entry.modelData.selected ? "rowSelected" : "row"
                                Accessible.name: entry.modelData.name || ""
                                ToolTip.visible: hovered && profileLabel.truncated
                                ToolTip.text: entry.modelData.name || ""
                                onClicked: if (!entry.modelData.active) sidebar.backend.send("selectProfile", JSON.stringify(entry.modelData.id))
                                contentItem: Row {
                                    spacing: Theme.spaceSm
                                    Swatch {
                                        color: entry.modelData.color
                                        anchors.verticalCenter: parent.verticalCenter
                                    }
                                    Text {
                                        id: profileLabel
                                        textFormat: Text.PlainText
                                        text: (entry.modelData.active ? "✓  " : "") + entry.modelData.name
                                        color: entry.modelData.selected ? Theme.text : Theme.textDim
                                        font.pixelSize: Theme.textBody
                                        elide: Text.ElideRight
                                        width: select.availableWidth - Theme.swatchSize - Theme.spaceSm
                                    }
                                }
                            }
                            CapButton {
                                visible: entry.modelData.selected
                                variant: "quietText"
                                text: "⋯"
                                Accessible.name: "Profile actions"
                                hPad: Theme.spaceSm
                                vPad: Theme.spaceXxs
                                onClicked: actions.popup()
                                Menu {
                                    id: actions
                                    MenuItem {
                                        text: "Rename"
                                        onTriggered: sidebar.backend.send("startRename", JSON.stringify(entry.modelData.id))
                                    }
                                    MenuItem {
                                        text: "Duplicate profile…"
                                        enabled: entry.modelData.active === true
                                        onTriggered: sidebar.backend.send("startNewProfile", "")
                                    }
                                    MenuItem {
                                        text: "Export…"
                                        onTriggered: {
                                            exportDialog.profileId = entry.modelData.id
                                            exportDialog.selectedFile = exportDialog.currentFolder + "/" + entry.modelData.exportFile
                                            exportDialog.open()
                                        }
                                    }
                                    MenuSeparator {}
                                    MenuItem {
                                        text: entry.modelData.deletable ? "Delete profile…" : "Restore defaults…"
                                        enabled: !!(entry.modelData.deletable || entry.modelData.revert)
                                        onTriggered: sidebar.ask(entry.modelData, entry.modelData.deletable ? "deleteProfile" : "revert")
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // "+ Blank profile…" and "Import…", or a name box once either is used.
        ColumnLayout {
            visible: sidebar.v.sidebar.newProfile === null && sidebar.v.sidebar.importName === null
            Layout.fillWidth: true
            spacing: Theme.spaceXxs
            CapButton {
                Layout.fillWidth: true
                variant: "accent"
                text: "+ Blank profile…"
                fontSize: Theme.textBody
                textAlign: Text.AlignLeft
                onClicked: sidebar.backend.send("startBlankProfile", "")
            }
            CapButton {
                Layout.fillWidth: true
                variant: "accent"
                text: "Import profile…"
                fontSize: Theme.textBody
                textAlign: Text.AlignLeft
                onClicked: importDialog.open()
            }
        }
        RowLayout {
            visible: sidebar.v.sidebar.importName !== null
            Layout.fillWidth: true
            spacing: Theme.spaceXxs
            TextBox {
                Layout.fillWidth: true
                placeholderText: "Name the imported profile"
                text: sidebar.v.sidebar.importName !== null ? sidebar.v.sidebar.importName : ""
                onVisibleChanged: if (visible) { forceActiveFocus(); selectAll() }
                onTextEdited: sidebar.backend.send("importNameChanged", JSON.stringify(text))
                onAccepted: sidebar.backend.send("submitImport", "")
                Keys.onEscapePressed: sidebar.backend.send("cancelImport", "")
            }
            CapButton {
                variant: "danger"
                text: "×"
                fontSize: Theme.textBody
                hPad: Theme.spaceSm
                vPad: Theme.spaceXxs
                onClicked: sidebar.backend.send("cancelImport", "")
            }
        }
        RowLayout {
            visible: sidebar.v.sidebar.newProfile !== null
            Layout.fillWidth: true
            spacing: Theme.spaceXxs
            TextBox {
                Layout.fillWidth: true
                placeholderText: sidebar.v.sidebar.blank ? "Blank profile name" : "Name the copy"
                text: sidebar.v.sidebar.newProfile !== null ? sidebar.v.sidebar.newProfile : ""
                onVisibleChanged: if (visible) forceActiveFocus()
                onTextEdited: sidebar.backend.send("newProfileChanged", JSON.stringify(text))
                onAccepted: sidebar.backend.send("submitNewProfile", "")
                Keys.onEscapePressed: sidebar.backend.send("cancelNewProfile", "")
            }
            CapButton {
                variant: "danger"
                text: "×"
                fontSize: Theme.textBody
                hPad: Theme.spaceSm
                vPad: Theme.spaceXxs
                onClicked: sidebar.backend.send("cancelNewProfile", "")
            }
        }
    }

    FileDialog {
        id: importDialog
        title: "Import a profile"
        fileMode: FileDialog.OpenFile
        currentFolder: StandardPaths.writableLocation(StandardPaths.DocumentsLocation)
        nameFilters: ["Venomap profiles (*.json)", "All files (*)"]
        onAccepted: sidebar.backend.send("importFile", JSON.stringify(sidebar.localPath(selectedFile)))
    }

    FileDialog {
        id: exportDialog
        property string profileId: ""
        title: "Export the profile"
        fileMode: FileDialog.SaveFile
        currentFolder: StandardPaths.writableLocation(StandardPaths.DocumentsLocation)
        nameFilters: ["Venomap profiles (*.json)"]
        defaultSuffix: "json"
        onAccepted: sidebar.backend.send("exportProfile", JSON.stringify({
            "id": profileId,
            "path": sidebar.localPath(selectedFile)
        }))
    }
}
