// SPDX-License-Identifier: GPL-3.0-or-later
pragma Singleton
import QtQuick

/// The two hearts of a favorite as images with a colour that the caller gives. The icon themes have no pair of a full and
/// an empty heart, and a coloured image works with every renderer, also the software renderer that has no shaders.
QtObject {
    readonly property string fullPath: "M8 14.2 2.1 8.3C.6 6.8.6 4.4 2.1 2.9s3.9-1.5 5.4 0l.5.5.5-.5c1.5-1.5 3.9-1.5 5.4 0s1.5 3.9 0 5.4z"
    readonly property string emptyPath: "M8 13.2 2.8 8C1.7 6.9 1.7 4.3 2.8 3.6c1.2-1 3.1-1 4.4.3l.8.8.8-.8c1.3-1.3 3.2-1.3 4.4-.3 1.1.7 1.1 3.3 0 4.4z"

    /// The image source of a heart. `colour` is a colour value, for example Kirigami.Theme.highlightColor.
    function source(full: bool, colour: color): string {
        const hex = Qt.rgba(colour.r, colour.g, colour.b, 1).toString();
        const shape = full ? `<path fill="${hex}" d="${fullPath}"/>` : `<path fill="none" stroke="${hex}" stroke-width="1.4" stroke-linejoin="round" d="${emptyPath}"/>`;
        const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">${shape}</svg>`;
        return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
    }
}
