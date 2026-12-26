import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: blocks
    property var model: []
    property var view: null
    property string prefix: ""
    spacing: 6

    Repeater {
        model: blocks.model.length
        Loader {
            id: block
            required property int index
            readonly property var part: blocks.model[index] ?? {}
            Layout.fillWidth: true
            Layout.leftMargin: part.indent ?? 0
            sourceComponent: part.image ? picture : part.body ? collapse : text

            Component {
                id: picture
                Item {
                    readonly property bool shown: !block.part.hidden || blocks.view.showInlines
                    function place(w) { return ({ center: (width - w) / 2, right: width - w })[block.part.align] ?? 0 }
                    implicitHeight: shown ? pic.height : reveal.implicitHeight
                    Image {
                        id: pic
                        visible: parent.shown
                        source: parent.shown ? block.part.image : ""
                        width: Math.min(implicitWidth, parent.width)
                        height: implicitWidth > 0 ? width * implicitHeight / implicitWidth : 0
                        x: parent.place(width)
                    }
                    PushButton {
                        id: reveal
                        visible: !parent.shown
                        text: block.part.nsfw ? qsTr("Show NSFW inline image") : qsTr("Show inline image")
                        x: parent.place(width)
                        onClicked: blocks.view.showInlines = true
                    }
                }
            }
            Component {
                id: text
                BBText {
                    width: blocks.width - block.Layout.leftMargin
                    // A string, so an unchanged block isn't laid out again on a new render.
                    html: block.part.html ?? ""
                    overlays: block.part.overlays ?? []
                    longWord: block.part.longWord ?? false
                    host: blocks.view
                }
            }
            Component {
                id: collapse
                Rectangle {
                    id: box
                    readonly property string key: blocks.prefix + block.part.collapse
                    readonly property bool open: blocks.view.expanded.includes(key)
                    property bool loaded: false
                    onOpenChanged: if (open) loaded = true
                    Component.onCompleted: loaded = open
                    implicitHeight: column.implicitHeight + 2
                    color: "transparent"
                    border.color: palette.mid
                    ColumnLayout {
                        id: column
                        x: 1
                        y: 1
                        width: parent.width - 2
                        spacing: 0
                        Item {
                            id: head
                            Layout.fillWidth: true
                            implicitHeight: parts.implicitHeight + 12
                            readonly property int first: Math.max(0, block.part.title.findIndex(t => t !== ""))
                            activeFocusOnTab: true
                            Accessible.role: Accessible.Button
                            Accessible.name: block.part.title.join(" ").trim()
                            Accessible.checkable: true
                            Accessible.checked: box.open
                            Accessible.onPressAction: blocks.view.toggleCollapse(box.key)
                            Keys.onPressed: (event) => {
                                if (![Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space].includes(event.key)) return
                                blocks.view.toggleCollapse(box.key)
                                event.accepted = true
                            }
                            ColumnLayout {
                                id: parts
                                x: 6
                                y: 6
                                width: parent.width - 12
                                Repeater {
                                    model: block.part.title
                                    ColumnLayout {
                                        id: part
                                        required property string modelData
                                        required property int index
                                        Layout.fillWidth: true
                                        Rectangle { visible: part.index > 0; Layout.fillWidth: true; implicitHeight: 1; color: palette.mid }
                                        Label {
                                            visible: part.modelData !== "" || part.index === head.first
                                            Layout.fillWidth: true
                                            font.bold: true
                                            textFormat: Text.PlainText
                                            wrapMode: Text.Wrap
                                            horizontalAlignment: ({ center: Text.AlignHCenter, right: Text.AlignRight, justify: Text.AlignJustify })[block.part.align] ?? Text.AlignLeft
                                            text: (part.index === head.first ? (box.open ? "▾ " : "▸ ") : "") + part.modelData
                                        }
                                    }
                                }
                            }
                            Rectangle { anchors.fill: parent; visible: head.activeFocus; color: "transparent"; border.color: palette.highlight; border.width: 2 }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: blocks.view.toggleCollapse(box.key)
                            }
                        }
                        Item {
                            Layout.fillWidth: true
                            implicitHeight: box.open ? content.implicitHeight + 6 : 0
                            Behavior on implicitHeight { NumberAnimation { duration: 200; easing.type: Easing.InOutQuad } }
                            visible: implicitHeight > 0
                            clip: true
                            Loader {
                                id: content
                                x: 6
                                width: parent.width - 12
                                active: box.loaded
                                source: "ProfileBlocks.qml"
                                onLoaded: {
                                    item.view = blocks.view
                                    item.prefix = blocks.prefix
                                    item.model = Qt.binding(() => block.part.body)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
