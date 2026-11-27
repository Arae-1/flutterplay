// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

/// Multi-selection state for a list or grid view.
/// Supports Ctrl+click toggle, Shift+click range selection from an anchor, Ctrl+A select all, and Escape clear.
QtObject {
    id: root

    /// Total number of items currently in the view/model.
    property int itemCount: 0
    /// Anchor row for Shift+click range selection.
    property int anchorIndex: -1
    /// Revision counter incremented on every selection change so QML bindings re-evaluate.
    property int revision: 0
    /// Internal map of selected row index -> true.
    property var _selected: ({})
    /// Number of currently selected items.
    property int count: 0

    readonly property bool hasSelection: count > 0

    onItemCountChanged: {
        if (count === 0) {
            return;
        }
        const next = {};
        let newCount = 0;
        const keys = Object.keys(_selected);
        for (let i = 0; i < keys.length; ++i) {
            const idx = parseInt(keys[i], 10);
            if (idx >= 0 && idx < itemCount) {
                next[idx] = true;
                newCount += 1;
            }
        }
        if (newCount !== count) {
            _selected = next;
            count = newCount;
            if (anchorIndex >= itemCount) {
                anchorIndex = -1;
            }
            revision += 1;
        }
    }

    function isSelected(index: int): bool {
        // Read revision so QML bindings re-evaluate when selection changes.
        revision;
        return _selected[index] === true;
    }

    function clear(): void {
        if (count === 0 && anchorIndex === -1) {
            return;
        }
        _selected = {};
        count = 0;
        anchorIndex = -1;
        revision += 1;
    }

    function toggle(index: int): void {
        if (index < 0 || index >= itemCount) {
            return;
        }
        const next = Object.assign({}, _selected);
        if (next[index]) {
            delete next[index];
        } else {
            next[index] = true;
        }
        _selected = next;
        count = Object.keys(next).length;
        anchorIndex = index;
        revision += 1;
    }

    function selectRange(toIndex: int): void {
        if (toIndex < 0 || toIndex >= itemCount) {
            return;
        }
        const from = anchorIndex >= 0 && anchorIndex < itemCount ? anchorIndex : toIndex;
        const lo = Math.min(from, toIndex);
        const hi = Math.max(from, toIndex);
        const next = Object.assign({}, _selected);
        for (let i = lo; i <= hi; ++i) {
            next[i] = true;
        }
        _selected = next;
        count = Object.keys(next).length;
        if (anchorIndex < 0) {
            anchorIndex = toIndex;
        }
        revision += 1;
    }

    function selectAll(): void {
        if (itemCount <= 0) {
            return;
        }
        const next = {};
        for (let i = 0; i < itemCount; ++i) {
            next[i] = true;
        }
        _selected = next;
        count = itemCount;
        if (anchorIndex < 0) {
            anchorIndex = 0;
        }
        revision += 1;
    }

    /// Returns a sorted array of selected indices.
    function selectedIndices(): var {
        const result = [];
        const keys = Object.keys(_selected);
        for (let i = 0; i < keys.length; ++i) {
            const idx = parseInt(keys[i], 10);
            if (idx >= 0 && idx < itemCount) {
                result.push(idx);
            }
        }
        result.sort((a, b) => a - b);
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
