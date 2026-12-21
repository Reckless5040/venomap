import QtQuick
import QtQuick.Controls.Basic

// The device drawing. Rust works out every shape (the same drawing code as
// the iced window); this replays them and passes the pointer back.
Item {
    id: holder
    required property var backend
    required property var v

    Canvas {
        id: canvas
        anchors.fill: parent
        antialiasing: true
        renderStrategy: Canvas.Cooperative

        function trace(ctx, d) {
            ctx.beginPath()
            let i = 0
            while (i < d.length) {
                const c = d[i++]
                if (c === "M") {
                    ctx.moveTo(d[i], d[i + 1]); i += 2
                } else if (c === "L") {
                    ctx.lineTo(d[i], d[i + 1]); i += 2
                } else if (c === "Q") {
                    ctx.quadraticCurveTo(d[i], d[i + 1], d[i + 2], d[i + 3]); i += 4
                } else if (c === "C") {
                    ctx.bezierCurveTo(d[i], d[i + 1], d[i + 2], d[i + 3], d[i + 4], d[i + 5]); i += 6
                } else if (c === "Z") {
                    ctx.closePath()
                }
            }
        }

        onPaint: {
            const ctx = getContext("2d")
            ctx.reset()
            if (width <= 0 || height <= 0)
                return
            const ops = JSON.parse(holder.backend.drawing(width, height))
            for (const op of ops) {
                if (op.t === "fill") {
                    trace(ctx, op.d)
                    ctx.fillStyle = op.c
                    ctx.fill()
                } else if (op.t === "stroke") {
                    trace(ctx, op.d)
                    ctx.strokeStyle = op.c
                    ctx.lineWidth = op.w
                    ctx.lineCap = op.cap
                    ctx.stroke()
                } else if (op.t === "text") {
                    ctx.font = op.size + "px \"" + Qt.application.font.family + "\", sans-serif"
                    ctx.fillStyle = op.c
                    ctx.textAlign = op.h
                    ctx.textBaseline = op.v
                    ctx.fillText(op.s, op.x, op.y)
                }
            }
        }
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()
    }

    Connections {
        target: holder.backend
        function onViewChanged() { canvas.requestPaint() }
    }

    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        ToolTip {
            x: Math.max(0, Math.min(parent.width - width, parent.mouseX + 12))
            y: Math.max(0, parent.mouseY - height - 12)
            visible: parent.containsMouse && holder.v.hovering
            delay: 450
            text: holder.v.hoverLabel || ""
        }
        cursorShape: holder.v.hovering ? Qt.PointingHandCursor : Qt.ArrowCursor
        onPositionChanged: (mouse) => holder.backend.pointer(false, mouse.x, mouse.y, width, height)
        onClicked: (mouse) => holder.backend.pointer(true, mouse.x, mouse.y, width, height)
        onExited: holder.backend.pointerLeft()
    }
}
