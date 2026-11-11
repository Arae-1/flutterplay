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

QString offlinePinErrorText(PinError error)
{
    switch (error) {
    case PinError::None:
    case PinError::Busy:
        return {};
    case PinError::NoServer:
        return i18nc("@info:status", "No server is set up.");
    case PinError::Unreachable:
        return i18nc("@info:status", "The server cannot be reached.");
    case PinError::NotFound:
        return i18nc("@info:status", "The server does not have it any more.");
    case PinError::ServerError:
        return i18nc("@info:status", "The server refused the request.");
    case PinError::Database:
        return i18nc("@info:status", "The library cache failed.");
    }
    return {};
}

QString offlineMoveErrorText(StorageMoveError error)
{
    switch (error) {
    case StorageMoveError::None:
        return {};
    case StorageMoveError::NotAbsolute:
        return i18nc("@info", "The folder is not valid.");
    case StorageMoveError::SameFolder:
        return i18nc("@info", "This folder is in use already.");
    case StorageMoveError::Nested:
        return i18nc("@info", "One folder is inside the other folder.");
    case StorageMoveError::NotUsable:
        return i18nc("@info", "The folder cannot be used. The application must be able to write to it.");
    case StorageMoveError::CopyFailed:
        return i18nc("@info", "The files could not be copied. The old folder is still in use.");
    case StorageMoveError::OldNotRemoved:
        return i18nc("@info", "The files moved. Some files in the old folder could not be removed.");
    }
    return {};
}

QString offlineStopReasonText(OfflineDownloader::StopReason reason)
{
    using Reason = OfflineDownloader::StopReason;
    switch (reason) {
    case Reason::NoStorage:
        return i18nc("@info:status", "The offline folder is not available.");
    case Reason::DiskFull:
        return i18nc("@info:status", "The disk is full.");
    case Reason::WriteError:
        return i18nc("@info:status", "The files cannot be written to the offline folder.");
    case Reason::None:
    case Reason::NoServer:
    case Reason::Moving:
    case Reason::NotAllowed:
    case Reason::UserPaused:
        break;
    }
    return {};
}
} // namespace Araeplay
