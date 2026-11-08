// SPDX-License-Identifier: GPL-3.0-or-later
pragma Singleton
import QtQuick

/// The scroll positions of the views in this session. The place keeps the positions in memory only: the application
/// does not save them. A view has a key that names its content. ScrollMemory reads and writes the positions.
QtObject {
    property var positions: ({})

    /// The position of the content of the key in pixels from the top, or 0 when the key is not known.
    function positionOf(key: string): real {
        return positions[key] ?? 0;
    }

    function setPosition(key: string, position: real): void {
        positions[key] = position;
    }
}
