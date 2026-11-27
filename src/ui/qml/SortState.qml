// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.flutterplay.app

/// The sort order of one list in one place of the window. The user's choice is saved for the kind of list (albums, artists, songs, playlists).
/// A list shows that choice when its field fits the list. Else it shows its default order.
QtObject {
    id: root

    /// The name of the place, for example "albums" or "albumSongs" (see sortContextName()).
    required property string context

    /// The kind of list: "albums", "artists", "songs", or "playlists".
    readonly property string listName: SortOptions.listName(context)
    /// The fields of the menu.
    readonly property var fields: SortOptions.fields(context)
    /// The saved order of the kind of list. The field is empty when the user chose nothing.
    readonly property sortSpec saved: AppSettings[listName + "Sort"]
    /// The order that the list shows.
    readonly property sortSpec sort: SortOptions.effective(context, saved)

    /// Choose an order. The choice is for all lists of this kind.
    function choose(field: string, descending: bool): void {
        AppSettings[listName + "Sort"] = SortOptions.make(field, descending);
    }
}
