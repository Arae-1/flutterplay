// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/offlinesettingsstore.h"

#include "core/offline/offlinesettings.h"
#include "ui/glue/appsettings.h"

namespace Araeplay
{
OfflineSettingsStore::OfflineSettingsStore(AppSettings *settings)
    : m_settings(settings)
{
}

QString OfflineSettingsStore::storageDirectory() const
{
    return m_settings ? m_settings->offlineSettings().storageDirectory : QString();
}

QString OfflineSettingsStore::qualityKey() const
{
    return m_settings ? m_settings->offlineSettings().quality.key() : OfflineQuality().key();
}

bool OfflineSettingsStore::storageChosen() const
{
    return m_settings && m_settings->offlineSettings().storageChosen;
}

void OfflineSettingsStore::store(const QString &storageDirectory, const QString &qualityKey, bool storageChosen)
{
    if (m_settings) {
        m_settings->setOfflineSettings(OfflineSettings::fromStored(storageDirectory, qualityKey, storageChosen));
    }
}
} // namespace Araeplay
