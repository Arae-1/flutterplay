// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/offlinetexts.h"

#include <KLocalizedString>

namespace Flutterplay::Shim
{
// The order of the cases is the order of the enum OfflineText in rust/crates/flutterplay-desktop-logic/src/offline_text.rs.
QString offlineText(std::uint8_t id, std::int32_t number)
{
    switch (id) {
    case 1:
        return i18nc("@info", "The disk is full.");
    case 2:
        return i18nc("@info", "The file could not be written.");
    case 3:
        return i18nc("@info", "The server answered with the error %1.", number);
    case 4:
        return i18nc("@info", "The server answered with an error.");
    case 5:
        return i18nc("@info", "The server could not make the file.");
    case 6:
        return i18nc("@info", "The server did not send an audio file.");
    case 7:
        return i18nc("@info", "The file that the server sent is too small.");
    case 8:
        return i18nc("@info", "The connection to the server failed.");
    case 9:
        return i18nc("@info", "The transfer stopped before the end of the file.");
    case 10:
        return i18nc("@info", "The download was cancelled.");
    case 11:
        return i18nc("@info", "The song is not in the library.");
    case 12:
        return i18nc("@info", "The library cache failed.");
    case 13:
        return i18nc("@info", "The file could not be downloaded.");
    case 14:
        return i18nc("@info:status", "No server is set up.");
    case 15:
        return i18nc("@info:status", "The server cannot be reached.");
    case 16:
        return i18nc("@info:status", "The server does not have it any more.");
    case 17:
        return i18nc("@info:status", "The server refused the request.");
    case 18:
        return i18nc("@info:status", "The library cache failed.");
    case 19:
        return i18nc("@info", "The folder is not valid.");
    case 20:
        return i18nc("@info", "This folder is in use already.");
    case 21:
        return i18nc("@info", "One folder is inside the other folder.");
    case 22:
        return i18nc("@info", "The folder cannot be used. The application must be able to write to it.");
    case 23:
        return i18nc("@info", "The files could not be copied. The old folder is still in use.");
    case 24:
        return i18nc("@info", "The files moved. Some files in the old folder could not be removed.");
    case 25:
        return i18nc("@info:status", "The offline folder is not available.");
    case 26:
        return i18nc("@info:status", "The disk is full.");
    case 27:
        return i18nc("@info:status", "The files cannot be written to the offline folder.");
    case 28:
        return i18nc("@info", "This path is not a folder.");
    case 29:
        return i18nc("@info", "The folder cannot be created.");
    case 30:
        return i18nc("@info", "The application cannot write to this folder.");
    default:
        return {};
    }
}
} // namespace Flutterplay::Shim
