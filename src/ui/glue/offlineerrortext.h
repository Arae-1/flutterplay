// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/offline/offlineerror.h"

#include <QString>

namespace Araeplay
{
/// The translated text of the reason that a file of the offline cache failed. Empty for no error.
QString offlineErrorText(const OfflineError &error);
} // namespace Araeplay
