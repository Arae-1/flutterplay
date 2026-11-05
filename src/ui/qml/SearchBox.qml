// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami

/// The search field of the window. It decides when a search starts:
/// - after the user stopped typing for "delay" ms, when the text has at least "minimumLength" characters,
/// - at once when the user presses Enter, also for a shorter text,
/// - never for a text of only white space. An empty field clears the search.
Kirigami.SearchField {
    id: root

    /// The fewest characters that start a search without Enter.
    readonly property int minimumLength: 3
    /// The pause in ms after the last key that starts a search.
    readonly property int delay: 400

    /// The user wants a search for the text. The text has no white space at the start and at the end.
    signal searchRequested(string text)
    /// The field is empty. The results are no longer for the text in the field.
    signal cleared

    // The field has its own timer for "accepted". It is shorter than the pause that the design needs.
    autoAccept: false

    onTextChanged: {
        const query = text.trim();
        if (query.length === 0) {
            pause.stop();
            cleared();
        } else if (query.length >= minimumLength) {
            pause.restart();
        } else {
            pause.stop();
        }
    }
    // Enter, and the button that clears the field.
    onAccepted: {
        pause.stop();
        const query = text.trim();
        if (query.length > 0) {
            searchRequested(query);
        }
    }

    Timer {
        id: pause

        interval: root.delay
        onTriggered: root.searchRequested(root.text.trim())
    }
}
