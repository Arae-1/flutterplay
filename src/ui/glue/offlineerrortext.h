// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/offline/offlinedownloader.h"
#include "core/offline/offlineerror.h"

#include <QString>

namespace Araeplay
{
/// The translated text of the reason that a file of the offline cache failed. Empty for no error.
QString offlineErrorText(const OfflineError &error);

/// The translated text of the reason that a pin failed. Empty for None, and empty for Busy: a pin that is stored now needs no message.
QString offlinePinErrorText(PinError error);

/// The translated text of the reason that a move of the folder failed or ended with a warning. Empty for None.
QString offlineMoveErrorText(StorageMoveError error);

/// The translated text of a stop reason that needs the user: NoStorage, DiskFull, and WriteError. Empty for the other reasons.
QString offlineStopReasonText(OfflineDownloader::StopReason reason);
} // namespace Araeplay
