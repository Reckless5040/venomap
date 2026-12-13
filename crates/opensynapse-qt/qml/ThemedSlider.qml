import QtQuick
import QtQuick.Controls.Basic

// A slider in the accent colour, like iced's.
Slider {
    id: slider
    focusPolicy: Qt.NoFocus
    background: Item {
        x: slider.leftPadding
        y: slider.topPadding + slider.availableHeight / 2 - height / 2
        implicitWidth: 120
        implicitHeight: 4
        width: slider.availableWidth
        height: 4
        Rectangle {
            anchors.fill: parent
            radius: 2
            color: Theme.keyHover
        }
        Rectangle {
            width: slider.visualPosition * parent.width
            height: parent.height
            radius: 2
            color: Theme.accent
        }
    }
    handle: Rectangle {
        x: slider.leftPadding + slider.visualPosition * (slider.availableWidth - width)
        y: slider.topPadding + slider.availableHeight / 2 - height / 2
        implicitWidth: 14
        implicitHeight: 14
        radius: 7
        color: slider.pressed ? Theme.accentPressed : (slider.hovered ? Theme.accentHover : Theme.accent)
        border.color: Theme.background
        border.width: 1
    }
}
