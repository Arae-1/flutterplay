// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

/// Multi-selection state for a list or grid view, keyed by stable item IDs.
/// Supports Ctrl+click toggle, Shift+click range selection from an anchor, Ctrl+A select all, and Escape clear.
QtObject {
    id: root

    /// Number of currently loaded items in the view/model.
    property int itemCount: 0
    /// Total number of matching items (may exceed itemCount for paginated models).
    property int totalItemCount: itemCount
    /// Optional model to watch for reset/removal/layout changes.
    property var model: null
    /// Optional function (index) => string returning the stable ID for row `index`.
    property var idForIndex: null
    /// Optional function () => void to load all remaining pages before selecting all.
    property var loadAll: null
    /// Anchor item ID for Shift+click range selection.
    property string anchorId: ""
    /// Revision counter incremented on every selection change so QML bindings re-evaluate.
    property int revision: 0
    /// Internal map of selected item ID -> true.
    property var _selected: ({})
    /// Number of currently selected items.
    property int count: 0

    readonly property bool hasSelection: count > 0

    function _idAt(index: int): string {
        if (index < 0 || index >= itemCount) {
            return "";
        }
        if (idForIndex) {
            const id = idForIndex(index);
            return id !== undefined && id !== null ? String(id) : "";
        }
        return String(index);
    }

    function _indexOfId(id: string): int {
        if (id.length === 0) {
            return -1;
        }
        for (let i = 0; i < itemCount; ++i) {
            if (_idAt(i) === id) {
                return i;
            }
        }
        return -1;
    }

    onItemCountChanged: {
        if (model === null) {
            reconcile();
        }
    }

    property Connections _modelConnections: Connections {
        target: root.model
        enabled: root.model !== null

        function onModelReset(): void {
            root.clear();
        }
        function onRowsRemoved(): void {
            root.reconcile();
        }
        function onLayoutChanged(): void {
            root.reconcile();
        }
    }

    function reconcile(): void {
        if (count === 0) {
            return;
        }
        const present = {};
        for (let i = 0; i < itemCount; ++i) {
            const id = _idAt(i);
            if (id.length > 0) {
                present[id] = true;
            }
        }
        const next = {};
        let newCount = 0;
        const keys = Object.keys(_selected);
        for (let i = 0; i < keys.length; ++i) {
            const id = keys[i];
            if (present[id]) {
                next[id] = true;
                newCount += 1;
            }
        }
        if (newCount !== count) {
            _selected = next;
            count = newCount;
            if (anchorId.length > 0 && !present[anchorId]) {
                anchorId = "";
            }
            revision += 1;
        }
    }

    function isSelected(index: int): bool {
        // Read revision so QML bindings re-evaluate when selection changes.
        revision;
        const id = _idAt(index);
        return id.length > 0 && _selected[id] === true;
    }

    function clear(): void {
        if (count === 0 && anchorId.length === 0) {
            return;
        }
        _selected = {};
        count = 0;
        anchorId = "";
        revision += 1;
    }

    function toggle(index: int): void {
        const id = _idAt(index);
        if (id.length === 0) {
            return;
        }
        const next = Object.assign({}, _selected);
        if (next[id]) {
            delete next[id];
        } else {
            next[id] = true;
        }
        _selected = next;
        count = Object.keys(next).length;
        anchorId = id;
        revision += 1;
    }

    function selectRange(toIndex: int): void {
        if (toIndex < 0 || toIndex >= itemCount) {
            return;
        }
        const anchorIdx = _indexOfId(anchorId);
        const from = anchorIdx >= 0 ? anchorIdx : toIndex;
        const lo = Math.min(from, toIndex);
        const hi = Math.max(from, toIndex);
        const next = Object.assign({}, _selected);
        for (let i = lo; i <= hi; ++i) {
            const id = _idAt(i);
            if (id.length > 0) {
                next[id] = true;
            }
        }
        _selected = next;
        count = Object.keys(next).length;
        if (anchorId.length === 0) {
            anchorId = _idAt(toIndex);
        }
        revision += 1;
    }

    function selectAll(): void {
        if (loadAll) {
            loadAll();
        }
        if (itemCount <= 0) {
            return;
        }
        const next = {};
        for (let i = 0; i < itemCount; ++i) {
            const id = _idAt(i);
            if (id.length > 0) {
                next[id] = true;
            }
        }
        _selected = next;
        count = Object.keys(next).length;
        if (anchorId.length === 0) {
            anchorId = _idAt(0);
        }
        revision += 1;
    }

    /// Returns an array of selected item IDs.
    function selectedIds(): var {
        return Object.keys(_selected);
    }

    /// Returns a sorted array of currently loaded row indices matching selected IDs.
    function selectedIndices(): var {
        const result = [];
        if (count === 0) {
            return result;
        }
        for (let i = 0; i < itemCount; ++i) {
            const id = _idAt(i);
            if (id.length > 0 && _selected[id] === true) {
                result.push(i);
            }
        }
        return result;
    }

    /// Handles a click on `index` with `modifiers`.
    /// Returns true if selection handled/consumed the click (Ctrl/Shift held, or selection was non-empty and cleared).
    function handleClick(index: int, modifiers: int): bool {
        if (modifiers & Qt.ShiftModifier) {
            selectRange(index);
            return true;
        }
        if (modifiers & Qt.ControlModifier) {
            toggle(index);
            return true;
        }
        if (count > 0) {
            clear();
            return true;
        }
        return false;
    }
}
