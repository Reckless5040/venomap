import QtQuick
import QtQuick.Layouts

// A problem the user can act on, outlined in red, with the fix when there
// is one.
Rectangle {
    id: banner
    required property var v
    required property var backend
    visible: v.banner !== null
    color: Theme.surface
    border.color: Theme.danger
    border.width: 1
    radius: Theme.radiusControl
    implicitHeight: visible ? row.implicitHeight + 2 * Theme.spaceSm : 0

    RowLayout {
        id: row
        anchors.fill: parent
        anchors.leftMargin: Theme.spaceLg
        anchors.rightMargin: Theme.spaceLg
        anchors.topMargin: Theme.spaceSm
        anchors.bottomMargin: Theme.spaceSm
        spacing: Theme.spaceSm
        Text {
            Layout.fillWidth: true
            text: banner.v.banner ? banner.v.banner.text : ""
            color: Theme.text
            font.pixelSize: Theme.textBody
            wrapMode: Text.WordWrap
        }
        CapButton {
            visible: banner.v.banner !== null && banner.v.banner.fix
            variant: "primary"
            text: "Fix permissions"
            fontSize: 16
            hPad: 10
            vPad: 5
            onClicked: banner.backend.send("fixPermissions", "")
        }
    }
}
