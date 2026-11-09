// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/offlineerrortext.h"

#include <KLocalizedString>

namespace Araeplay
{
QString offlineErrorText(const OfflineError &error)
{
    using Code = OfflineError::Code;
    switch (error.code()) {
    case Code::None:
        return {};
    case Code::DiskFull:
        return i18nc("@info", "The disk is full.");
    case Code::WriteError:
        return i18nc("@info", "The file could not be written.");
    case Code::HttpError:
        return error.status() > 0 ? i18nc("@info", "The server answered with the error %1.", error.status())
                                  : i18nc("@info", "The server answered with an error.");
    case Code::ServerError:
        return i18nc("@info", "The server could not make the file.");
    case Code::RefusedBody:
        return i18nc("@info", "The server did not send an audio file.");
    case Code::TooSmall:
        return i18nc("@info", "The file that the server sent is too small.");
    case Code::Network:
        return i18nc("@info", "The connection to the server failed.");
    case Code::Truncated:
        return i18nc("@info", "The transfer stopped before the end of the file.");
    case Code::Cancelled:
        return i18nc("@info", "The download was cancelled.");
    case Code::NotInLibrary:
        return i18nc("@info", "The song is not in the library.");
    case Code::Database:
        return i18nc("@info", "The library cache failed.");
    case Code::Unknown:
        break;
    }
    return i18nc("@info", "The file could not be downloaded.");
}
} // namespace Araeplay
