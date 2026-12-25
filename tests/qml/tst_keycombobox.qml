import QtQuick
import QtQuick.Controls
import QtTest

// KeyComboBox: typing in the open list moves to the first matching item, Enter chooses it. Run by
// tests/smoke.sh with each style.
Item {
    width: 300; height: 200
    KeyComboBox { id: box; model: ["Alpha", "Beta", "Bravo", "Charlie"] }
    SignalSpy { id: activated; target: box; signalName: "activated" }
    TestCase {
        when: windowShown
        function test_typing_selects_and_enter_chooses() {
            activated.clear()
            box.forceActiveFocus()
            box.popup.open()
            wait(300)
            // Qt's own search, in styles that have it in the list, takes the first letter only.
            keyClick("c")
            wait(100)
            keyClick(Qt.Key_Return)
            wait(100)
            compare(box.currentText, "Charlie")
            compare(activated.count, 1)
        }
        function test_typed_text_narrows_down() {
            if (!box.menuList) skip("the style's own search")
            box.popup.open()
            wait(300)
            keyClick("b")
            keyClick("r")
            keyClick(Qt.Key_Return)
            wait(100)
            compare(box.currentText, "Bravo")
        }
    }
}
