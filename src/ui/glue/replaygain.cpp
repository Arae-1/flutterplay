// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/replaygain.h"

#include <KLocalizedString>

#include <QVariantMap>

namespace Araeplay
{
ReplayGain::ReplayGain(QObject *parent)
    : QObject(parent)
{
}

QVariantList ReplayGain::modes() const
{
    const auto entry = [](ReplayGainSettings::Mode mode, const QString &name) {
        return QVariantMap{{QStringLiteral("value"), static_cast<int>(mode)}, {QStringLiteral("name"), name}};
    };
    return {
        entry(ReplayGainSettings::Mode::Off, i18nc("@item:inlistbox ReplayGain mode", "Off")),
        entry(ReplayGainSettings::Mode::Track, i18nc("@item:inlistbox ReplayGain mode", "Track")),
        entry(ReplayGainSettings::Mode::Album, i18nc("@item:inlistbox ReplayGain mode", "Album")),
        entry(ReplayGainSettings::Mode::Auto, i18nc("@item:inlistbox ReplayGain mode", "Album in order, else track")),
    };
}

void ReplayGain::setSettings(const ReplayGainSettings &settings)
{
    const ReplayGainSettings clamped = settings.clamped();
    if (clamped != m_settings) {
        m_settings = clamped;
        Q_EMIT settingsChanged();
    }
}

void ReplayGain::setMode(int mode)
{
    if (mode < static_cast<int>(ReplayGainSettings::Mode::Off) || mode > static_cast<int>(ReplayGainSettings::Mode::Auto)) {
        return;
    }
    ReplayGainSettings settings = m_settings;
    settings.mode = static_cast<ReplayGainSettings::Mode>(mode);
    setSettings(settings);
}

void ReplayGain::setPreampDb(double db)
{
    ReplayGainSettings settings = m_settings;
    settings.preampDb = db;
    setSettings(settings);
}

void ReplayGain::setFallbackDb(double db)
{
    ReplayGainSettings settings = m_settings;
    settings.fallbackDb = db;
    setSettings(settings);
}

void ReplayGain::setPreventClipping(bool prevent)
{
    ReplayGainSettings settings = m_settings;
    settings.preventClipping = prevent;
    setSettings(settings);
}
} // namespace Araeplay
