import QtQuick
import QtQuick.Controls.Basic

// The drop-down, in the same material as a resting cap; its open list is a
// raised panel with the chosen row in the soft accent.
ComboBox {
    id: box
    property string placeholder: ""
    focusPolicy: Qt.NoFocus
    font.pixelSize: Theme.textSmall
    textRole: "label"
    valueRole: "value"
    hoverEnabled: true

    contentItem: Text {
        leftPadding: Theme.spaceMd
        rightPadding: box.indicator.width + Theme.spaceXs
        text: box.currentIndex < 0 ? box.placeholder : box.displayText
        font: box.font
        color: box.currentIndex < 0 ? Theme.textFaint : Theme.text
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }
    indicator: Text {
        x: box.width - width - Theme.spaceMd
        y: (box.height - height) / 2
        text: "▾"
        color: Theme.textDim
        font.pixelSize: Theme.textSmall
    }
    background: Rectangle {
        implicitWidth: 120
        implicitHeight: 28
        radius: Theme.radiusControl
        color: box.hovered || box.popup.visible ? Theme.keyHover : Theme.key
        border.color: Theme.capEdge
        border.width: 1
    }
    delegate: ItemDelegate {
        id: row
        required property var modelData
        required property int index
        width: ListView.view.width
        hoverEnabled: true
        contentItem: Text {
            text: row.modelData.label
            color: Theme.text
            font.pixelSize: Theme.textSmall
            elide: Text.ElideRight
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            color: row.index === box.currentIndex || row.hovered ? Theme.accentSoft : "transparent"
            radius: Theme.radiusControl
        }
    }
    popup: Popup {
        y: box.height + 2
        width: box.width
        implicitHeight: Math.min(contentItem.implicitHeight + 2 * padding, 320)
        padding: 2
        contentItem: ListView {
            clip: true
            implicitHeight: contentHeight
            model: box.popup.visible ? box.delegateModel : null
            currentIndex: box.highlightedIndex
            ScrollIndicator.vertical: ScrollIndicator {}
        }
        background: Rectangle {
            color: Theme.raised
            radius: Theme.radiusControl
            border.color: Theme.line
            border.width: 1
        }
    }
}
