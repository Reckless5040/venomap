import QtQuick
import QtQuick.Controls.Basic

// A text box, as iced draws its own: the window's background colour, a
// hairline border, and the accent border while typing in it.
TextField {
    id: field
    property real fontSize: Theme.textBody
    font.pixelSize: fontSize
    color: Theme.text
    placeholderTextColor: Theme.textFaint
    selectionColor: Theme.accent
    selectedTextColor: Theme.accentText
    padding: 5
    background: Rectangle {
        implicitWidth: 60
        radius: 2
        color: Theme.background
        border.width: 1
        border.color: field.activeFocus ? Theme.accent : (field.hovered ? Theme.textFaint : Theme.lineStrong)
    }
}
