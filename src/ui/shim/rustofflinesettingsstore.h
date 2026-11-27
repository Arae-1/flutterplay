// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "flutterplay_desktop/src/app_settings.cxxqt.h"
#include "ui/shim/offlinesettingsstore.h"

#include <QPointer>

namespace Flutterplay::Shim
{
/// The stored offline settings of the application for the Rust object Offline, backed by Rust AppSettings.
class RustOfflineSettingsStore : public OfflineSettingsStore
{
public:
    explicit RustOfflineSettingsStore(Rust::AppSettings *settings)
        : m_settings(settings)
    {
    }

    QString storageDirectory() const override
    {
        return m_settings ? m_settings->offlineStorageDirectory() : QString();
    }

    QString qualityKey() const override
    {
        return m_settings ? m_settings->offlineQualityKey() : QStringLiteral("original");
    }

    bool storageChosen() const override
    {
        return m_settings && m_settings->offlineStorageChosen();
    }

    void store(const QString &storageDirectory, const QString &qualityKey, bool storageChosen) override
    {
        if (m_settings) {
            m_settings->setOfflineSettings(storageDirectory, qualityKey, storageChosen);
        }
    }

private:
    QPointer<Rust::AppSettings> m_settings;
};
} // namespace Flutterplay::Shim
