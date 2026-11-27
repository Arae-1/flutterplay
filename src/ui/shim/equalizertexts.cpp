// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/equalizertexts.h"

#include <KLocalizedString>

#include <QHash>
#include <QVariantMap>

namespace Flutterplay::Shim
{
QString equalizerPresetTitle(const QString &id)
{
    static const QHash<QString, KLocalizedString> names = {
        {QStringLiteral("flat"), ki18nc("@item:inlistbox equalizer preset", "Flat")},
        {QStringLiteral("bass-boost"), ki18nc("@item:inlistbox equalizer preset", "Bass boost")},
        {QStringLiteral("treble-boost"), ki18nc("@item:inlistbox equalizer preset", "Treble boost")},
        {QStringLiteral("loudness"), ki18nc("@item:inlistbox equalizer preset", "Loudness")},
        {QStringLiteral("vocal"), ki18nc("@item:inlistbox equalizer preset", "Vocal")},
        {QStringLiteral("rock"), ki18nc("@item:inlistbox equalizer preset", "Rock")},
        {QStringLiteral("pop"), ki18nc("@item:inlistbox equalizer preset", "Pop")},
        {QStringLiteral("jazz"), ki18nc("@item:inlistbox equalizer preset", "Jazz")},
        {QStringLiteral("classical"), ki18nc("@item:inlistbox equalizer preset", "Classical")},
        {QStringLiteral("electronic"), ki18nc("@item:inlistbox equalizer preset", "Electronic")},
    };
    const auto it = names.constFind(id);
    return it == names.constEnd() ? id : it->toString();
}

QStringList equalizerBandLabels()
{
    return {
        i18nc("@label:slider equalizer band, frequency in hertz", "31"),
        i18nc("@label:slider equalizer band, frequency in hertz", "62"),
        i18nc("@label:slider equalizer band, frequency in hertz", "125"),
        i18nc("@label:slider equalizer band, frequency in hertz", "250"),
        i18nc("@label:slider equalizer band, frequency in hertz", "500"),
        i18nc("@label:slider equalizer band, frequency in kilohertz", "1k"),
        i18nc("@label:slider equalizer band, frequency in kilohertz", "2k"),
        i18nc("@label:slider equalizer band, frequency in kilohertz", "4k"),
        i18nc("@label:slider equalizer band, frequency in kilohertz", "8k"),
        i18nc("@label:slider equalizer band, frequency in kilohertz", "16k"),
    };
}

QString replayGainModeName(int mode)
{
    switch (mode) {
    case 0:
        return i18nc("@item:inlistbox ReplayGain mode", "Off");
    case 1:
        return i18nc("@item:inlistbox ReplayGain mode", "Track");
    case 2:
        return i18nc("@item:inlistbox ReplayGain mode", "Album");
    case 3:
        return i18nc("@item:inlistbox ReplayGain mode", "Album in order, else track");
    default:
        return QString();
    }
}

QVariant equalizerPresetEntry(const QString &id, const QString &name, bool builtIn)
{
    return QVariantMap{{QStringLiteral("id"), id}, {QStringLiteral("name"), name}, {QStringLiteral("builtIn"), builtIn}};
}

QVariant replayGainModeEntry(int mode)
{
    return QVariantMap{{QStringLiteral("value"), mode}, {QStringLiteral("name"), replayGainModeName(mode)}};
}
} // namespace Flutterplay::Shim
