// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "ui/shim/offlinesettingsstore.h"

#include <QPointer>

namespace Araeplay
{
class AppSettings;

/// The stored offline settings of the application, for the Rust object Offline. The class reads and writes the values through
/// AppSettings. The class ends with the removal of AppSettings (slice S11 replaces both). When the settings are gone, the class
/// gives the default values and stores nothing.
class OfflineSettingsStore : public Shim::OfflineSettingsStore
{
public:
    explicit OfflineSettingsStore(AppSettings *settings);

    QString storageDirectory() const override;
    QString qualityKey() const override;
    bool storageChosen() const override;
    void store(const QString &storageDirectory, const QString &qualityKey, bool storageChosen) override;

private:
    QPointer<AppSettings> m_settings;
};
} // namespace Araeplay
