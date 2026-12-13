#pragma once

#include <QtCore/QString>
#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>

// Names the app to the desktop: the desktop file it belongs to (on Wayland
// this is its app id, which is how the taskbar finds its icon) and the icon
// its windows carry.
inline void setAppIdentity(const QString& desktopFileName, const QString& iconName)
{
    QGuiApplication::setDesktopFileName(desktopFileName);
    QGuiApplication::setWindowIcon(QIcon::fromTheme(iconName));
}
