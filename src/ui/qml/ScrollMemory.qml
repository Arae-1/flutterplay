// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

/// Keeps the scroll position of a Flickable (a list, a grid, or the view of a scrollable page) for the whole session.
/// A new view with the same key starts at the position that the last view with this key had. A view also goes back to
/// its position when its model resets, for example when the library changes. The content of a view loads while the
/// view runs, so the helper waits until the content is tall enough. A touch or a wheel of the user ends the wait.
/// Use it as a child of the view: `ScrollMemory { view: root; key: "albums" }`.
QtObject {
    id: root

    /// The view that scrolls.
    required property Flickable view
    /// The name of the content of the view. An empty key switches the helper off.
    required property string key

    /// True while the owner of the view still fills it with content that the model does not report, for example the
    /// result of a search that is on its way.
    property bool busy: false

    /// The position that the helper waits to restore, in pixels from the top of the content.
    property real wanted: 0
    /// The helper waits for content that is tall enough.
    property bool pending: false
    /// The view has shown rows once. A page sets its sort order while it starts. The model then starts again before it gave any row. This must not end the wait for the position.
    property bool populated: false

    readonly property var model: view["model"] ?? null
    /// The view has all the rows that exist. A view without a model has all its content.
    readonly property bool complete: !busy && (model === null || (model.totalCount >= 0 && !model.loading && view.count >= model.totalCount))
    /// The position of the view in pixels from the top of the content.
    readonly property real position: view.contentY - view.originY
    /// The greatest position that the content allows now.
    readonly property real maximum: Math.max(0, view.contentHeight - view.height + view.topMargin + view.bottomMargin)

    function restoreFrom(position: real): void {
        wanted = position;
        pending = position > 0;
        apply();
    }

    /// Show the top of the view and forget the position that the helper waits for. The helper does this by itself when the model
    /// gets a new sort order (the signal sortChanged() comes after the reset of the model, which asked for the old position).
    function toTop(): void {
        pending = false;
        wanted = 0;
        view.contentY = view.originY;
    }

    function apply(): void {
        if (!pending) {
            return;
        }
        if (maximum >= wanted) {
            pending = false;
            view.contentY = wanted + view.originY;
        } else if (complete) {
            // All the rows are there. The view may not have its final height yet, so it gets a short time to grow.
            settle.restart();
        } else if (position < maximum) {
            // The model loads the next rows when the view comes to the end of the rows that it has.
            view.contentY = maximum + view.originY;
        }
    }

    property Timer settle: Timer {
        interval: 300
        onTriggered: {
            if (root.pending && root.complete) {
                // The content is shorter than before. The view shows the end.
                root.pending = false;
                root.view.contentY = root.maximum + root.view.originY;
            }
        }
    }

    onPositionChanged: {
        // A view that waits starts at the top, and a reset of the model sets it to the top. Neither is a choice of the user.
        if (!pending && key.length > 0) {
            ScrollPositions.setPosition(key, position);
        }
    }
    onCompleteChanged: apply()
    onKeyChanged: restoreFrom(key.length > 0 ? ScrollPositions.positionOf(key) : 0)

    Component.onCompleted: restoreFrom(key.length > 0 ? ScrollPositions.positionOf(key) : 0)

    property Connections viewConnections: Connections {
        target: root.view

        function onContentHeightChanged(): void {
            root.apply();
        }
        function onMovementStarted(): void {
            root.pending = false;
        }
        function onCountChanged(): void {
            if (root.view.count > 0) {
                root.populated = true;
            }
        }
    }

    property Connections modelConnections: Connections {
        target: root.model
        ignoreUnknownSignals: true

        function onModelAboutToBeReset(): void {
            if (root.populated) {
                root.restoreFrom(root.position);
            }
        }
        function onSortChanged(): void {
            if (root.populated) {
                root.toTop();
            }
        }
    }
}
