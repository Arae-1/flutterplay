// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/replaygain.h"

#include <QObject>
#include <QVariantList>

namespace Araeplay
{
/// The ReplayGain options for the user interface. The object does not store anything and does not know the player.
/// The application gives the settings to the playback controller (Playback), and the settings object stores them (AppSettings).
class ReplayGain : public QObject
{
    Q_OBJECT
    /// The mode as the number of ReplayGainSettings::Mode: 0 off, 1 track, 2 album, 3 auto. Use the list "modes" for the names.
    Q_PROPERTY(int mode READ mode WRITE setMode NOTIFY settingsChanged)
    /// The modes in the order of their numbers: maps with "value" (the number) and "name" (translated).
    Q_PROPERTY(QVariantList modes READ modes CONSTANT)
    /// The preamp in dB.
    Q_PROPERTY(double preampDb READ preampDb WRITE setPreampDb NOTIFY settingsChanged)
    /// The gain in dB of a song that has no gain value.
    Q_PROPERTY(double fallbackDb READ fallbackDb WRITE setFallbackDb NOTIFY settingsChanged)
    Q_PROPERTY(bool preventClipping READ preventClipping WRITE setPreventClipping NOTIFY settingsChanged)
    Q_PROPERTY(double minPreampDb READ minPreampDb CONSTANT)
    Q_PROPERTY(double maxPreampDb READ maxPreampDb CONSTANT)
    Q_PROPERTY(double minFallbackDb READ minFallbackDb CONSTANT)
    Q_PROPERTY(double maxFallbackDb READ maxFallbackDb CONSTANT)

public:
    explicit ReplayGain(QObject *parent = nullptr);

    int mode() const
    {
        return static_cast<int>(m_settings.mode);
    }
    void setMode(int mode);
    QVariantList modes() const;
    double preampDb() const
    {
        return m_settings.preampDb;
    }
    void setPreampDb(double db);
    double fallbackDb() const
    {
        return m_settings.fallbackDb;
    }
    void setFallbackDb(double db);
    bool preventClipping() const
    {
        return m_settings.preventClipping;
    }
    void setPreventClipping(bool prevent);
    double minPreampDb() const
    {
        return ReplayGainSettings::kMinPreampDb;
    }
    double maxPreampDb() const
    {
        return ReplayGainSettings::kMaxPreampDb;
    }
    double minFallbackDb() const
    {
        return ReplayGainSettings::kMinFallbackDb;
    }
    double maxFallbackDb() const
    {
        return ReplayGainSettings::kMaxFallbackDb;
    }

    const ReplayGainSettings &settings() const
    {
        return m_settings;
    }
    /// Set all values at once. The values are moved to their ranges.
    void setSettings(const ReplayGainSettings &settings);

Q_SIGNALS:
    void settingsChanged();

private:
    ReplayGainSettings m_settings;
};
} // namespace Araeplay
