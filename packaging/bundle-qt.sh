#!/bin/sh
# Copies the part of a Qt install that venomap-ui needs into a folder that
# a package installs as /usr/lib/venomap/qt, for distros whose own Qt is
# too old for the window (it needs 6.5 or newer).
#
#   packaging/bundle-qt.sh QT_DIR DEST BINARY
#
# QT_DIR is a Qt install such as aqtinstall's 6.8.3/gcc_64. BINARY is the
# venomap-ui built with VENOMAP_BUNDLED_QT set. The Qt libraries copied are
# the ones that binary, the plugins and the QML modules load, and only
# those. Qt's own system dependencies (libxcb, wayland, fontconfig...) come
# from the distro and are listed in the package's Depends.
set -eu

qt=$1
dest=$2
binary=$3

rm -rf "$dest"
mkdir -p "$dest/lib" "$dest/plugins" "$dest/qml"

# Plugins: the X11 and Wayland platforms and what they load, the desktop
# portal theme (light or dark, and the file dialog), input methods, and SVG.
for dir in platforms wayland-decoration-client wayland-graphics-integration-client \
    wayland-shell-integration xcbglintegrations platforminputcontexts; do
    cp -a "$qt/plugins/$dir" "$dest/plugins/"
done
rm -f "$dest/plugins/platforms/libqvnc.so" "$dest/plugins/platforms/libqlinuxfb.so" \
    "$dest/plugins/platforms/libqeglfs.so" "$dest/plugins/platforms/libqminimalegl.so" \
    "$dest/plugins/platforms/libqvkkhrdisplay.so"
mkdir -p "$dest/plugins/platformthemes" "$dest/plugins/imageformats" "$dest/plugins/iconengines"
cp -a "$qt/plugins/platformthemes/libqxdgdesktopportal.so" "$dest/plugins/platformthemes/"
cp -a "$qt/plugins/imageformats/libqsvg.so" "$dest/plugins/imageformats/"
cp -a "$qt/plugins/iconengines/libqsvgicon.so" "$dest/plugins/iconengines/"

# QML modules the window imports: QtQuick (Controls.Basic, Layouts,
# Dialogs, Templates, Window), QtQml and QtCore. The other control styles
# and the QtQuick add-ons the window does not use are left out.
cp -a "$qt/qml/QtQml" "$qt/qml/QtCore" "$qt/qml/QtQuick" "$dest/qml/"
for unused in Controls/Fusion Controls/FluentWinUI3 Controls/Imagine Controls/Material \
    Controls/Universal Controls/iOS Controls/macOS Controls/Windows \
    Effects LocalStorage NativeStyle Particles Pdf Shapes Timeline tooling VectorImage \
    VirtualKeyboard; do
    rm -rf "$dest/qml/QtQuick/$unused"
done
rm -rf "$dest/qml/QtQml/XmlListModel"

# The Qt libraries all of the above load, and Qt's own ICU, followed until
# nothing new turns up.
needed() {
    readelf -d "$1" 2>/dev/null | sed -n 's/.*(NEEDED).*\[\(lib\(Qt6\|icu\)[^]]*\)\]/\1/p'
}
queue=$(printf '%s\n' "$binary"; find "$dest/plugins" "$dest/qml" -name '*.so')
while [ -n "$queue" ]; do
    next=""
    for file in $queue; do
        for lib in $(needed "$file"); do
            [ -e "$dest/lib/$lib" ] && continue
            [ -e "$qt/lib/$lib" ] || { echo "missing $lib, needed by $file" >&2; exit 1; }
            # Under the name the loader asks for, as a file: packaging tools
            # copy a symlink's target, which would store each library twice.
            cp -L "$qt/lib/$lib" "$dest/lib/$lib"
            next="$next $dest/lib/$lib"
        done
    done
    queue=$next
done

# Debug symbols are not shipped.
find "$dest" -name '*.debug' -delete
echo "bundled Qt: $(du -sh "$dest" | cut -f1) in $dest"
