import QtCore
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts

// The profile list: a row per profile, with Rename, Export and Revert under
// the selected one, and "+ New profile" and "Import" at the bottom.
Rectangle {
    id: sidebar
    required property var v
    required property var backend
    color: Theme.surface
    implicitWidth: Theme.profileListWidth

    // Lines "Rename" and "Revert to shipped" up under a row's name.
    readonly property real indent: Theme.swatchSize + Theme.spaceSm + Theme.spaceMd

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
                                onClicked: sidebar.backend.send("selectProfile", JSON.stringify(entry.modelData.id))
                                contentItem: Row {
                                    spacing: Theme.spaceSm
                                    Swatch {
                                        color: entry.modelData.color
                                        anchors.verticalCenter: parent.verticalCenter
                                    }
                                    Text {
                                        text: entry.modelData.name
                                        color: entry.modelData.selected ? Theme.text : Theme.textDim
                                        font.pixelSize: Theme.textBody
                                        elide: Text.ElideRight
                                        width: select.availableWidth - Theme.swatchSize - Theme.spaceSm
                                    }
                                }
                            }
                            CapButton {
                                visible: entry.modelData.deletable
                                variant: "danger"
                                text: "×"
                                fontSize: Theme.textBody
                                hPad: Theme.spaceSm
                                vPad: Theme.spaceXxs
                                onClicked: sidebar.backend.send("deleteProfile", JSON.stringify(entry.modelData.id))
                            }
                        }

                        CapButton {
                            visible: entry.modelData.renaming === null && entry.modelData.rename
                            variant: "accent"
                            text: "Rename"
                            hPad: sidebar.indent
                            vPad: Theme.spaceXxs
                            onClicked: sidebar.backend.send("startRename", JSON.stringify(entry.modelData.id))
                        }
                        CapButton {
                            visible: entry.modelData.renaming === null && entry.modelData.export
                            variant: "accent"
                            text: "Export…"
                            hPad: sidebar.indent
                            vPad: Theme.spaceXxs
                            onClicked: {
                                exportDialog.profileId = entry.modelData.id
                                exportDialog.selectedFile = exportDialog.currentFolder + "/" + entry.modelData.exportFile
                                exportDialog.open()
                            }
                        }
                        CapButton {
                            visible: entry.modelData.renaming === null && entry.modelData.revert
                            variant: "accent"
                            text: "Revert to shipped"
                            hPad: sidebar.indent
                            vPad: Theme.spaceXxs
                            onClicked: sidebar.backend.send("revert", "")
                        }
                    }
                }
            }
        }

        // "+ New profile" and "Import…", or a name box once either is used.
        ColumnLayout {
            visible: sidebar.v.sidebar.newProfile === null && sidebar.v.sidebar.importName === null
            Layout.fillWidth: true
            spacing: Theme.spaceXxs
            CapButton {
                Layout.fillWidth: true
                variant: "accent"
                text: "+ New profile"
                fontSize: Theme.textBody
                textAlign: Text.AlignLeft
                onClicked: sidebar.backend.send("startNewProfile", "")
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
                placeholderText: "Name your profile"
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
