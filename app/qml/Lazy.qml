import QtQuick

// Made on first use, then kept: building every dialog up front cost ~6,000 objects and ~17 MB per
// tab. Entry points pass through; `get()` for the rest.
QtObject {
    required property Component component
    required property Item host
    property var item: null
    function get() { return item ?? (item = component.createObject(host)) }
    function open() { get().open() }
    function openNow() { get().openNow() }
    function openFor(...args) { get().openFor(...args) }
    function close() { item?.close() }
}
