import QtQuick

// The status dot: green while live, faint otherwise.
Rectangle {
    property bool live: false
    width: Theme.statusDotSize
    height: Theme.statusDotSize
    radius: width / 2
    color: live ? Theme.ok : Theme.textFaint
}
