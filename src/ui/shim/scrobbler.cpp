// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/scrobbler.h"

#include <KLocalizedString>

#include <QCoreApplication>
#include <QEventLoop>

namespace Araeplay::Shim
{
QString scrobbleStorageText(const QString &reason)
{
    return i18nc("@info", "Plays cannot be saved for the server: %1", reason);
}

void processEventsBriefly()
{
    QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
}
} // namespace Araeplay::Shim
