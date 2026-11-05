// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/equalizer.h"

#include <KLocalizedString>

#include <QVariantMap>

#include <algorithm>

namespace Araeplay
{
namespace
{
QString userPresetId(const QString &name)
{
    return QStringLiteral("user:") + name;
}
} // namespace

Equalizer::Equalizer(MpvPlayer *player, QObject *parent)
    : QObject(parent)
    , m_player(player)
{
}

QVariantList Equalizer::gainsDb() const
{
    QVariantList gains;
    for (double gain : m_settings.gainsDb) {
        gains.append(gain);
    }
    return gains;
}

QStringList Equalizer::bandLabels() const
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

QString Equalizer::presetName(const EqualizerPreset &preset)
{
    if (!preset.isBuiltIn()) {
        return preset.name;
    }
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
    const auto it = names.constFind(preset.id);
    return it == names.constEnd() ? preset.id : it->toString();
}

QVariantList Equalizer::presets() const
{
    QVariantList result;
    const auto append = [&result](const EqualizerPreset &preset) {
        result.append(QVariantMap{{QStringLiteral("id"), preset.id}, {QStringLiteral("name"), presetName(preset)}, {QStringLiteral("builtIn"), preset.isBuiltIn()}});
    };
    for (const EqualizerPreset &preset : builtInEqualizerPresets()) {
        append(preset);
    }
    for (const EqualizerPreset &preset : m_userPresets) {
        append(preset);
    }
    return result;
}

QString Equalizer::currentPreset() const
{
    const auto matches = [this](const EqualizerPreset &preset) {
        return preset.gainsDb == m_settings.gainsDb && preset.preampDb == m_settings.preampDb;
    };
    for (const EqualizerPreset &preset : builtInEqualizerPresets()) {
        if (matches(preset)) {
            return preset.id;
        }
    }
    const auto user = std::find_if(m_userPresets.cbegin(), m_userPresets.cend(), matches);
    return user == m_userPresets.cend() ? QString() : user->id;
}

const EqualizerPreset *Equalizer::findPreset(const QString &id) const
{
    for (const EqualizerPreset &preset : builtInEqualizerPresets()) {
        if (preset.id == id) {
            return &preset;
        }
    }
    const auto user = std::find_if(m_userPresets.cbegin(), m_userPresets.cend(), [&id](const EqualizerPreset &preset) {
        return preset.id == id;
    });
    return user == m_userPresets.cend() ? nullptr : &*user;
}

void Equalizer::update(const EqualizerSettings &settings)
{
    const EqualizerSettings clamped = settings.clamped();
    if (clamped == m_settings) {
        return;
    }
    m_settings = clamped;
    m_player->setEqualizer(m_settings);
    Q_EMIT settingsChanged();
}

void Equalizer::setEnabled(bool enabled)
{
    EqualizerSettings settings = m_settings;
    settings.enabled = enabled;
    update(settings);
}

void Equalizer::setPreampDb(double db)
{
    EqualizerSettings settings = m_settings;
    settings.preampDb = db;
    update(settings);
}

void Equalizer::setAutoHeadroom(bool enabled)
{
    EqualizerSettings settings = m_settings;
    settings.autoHeadroom = enabled;
    update(settings);
}

void Equalizer::setGain(int band, double db)
{
    if (band < 0 || band >= EqualizerSettings::kBands) {
        return;
    }
    EqualizerSettings settings = m_settings;
    settings.gainsDb[band] = db;
    update(settings);
}

void Equalizer::setSettings(const EqualizerSettings &settings)
{
    update(settings);
}

void Equalizer::applyPreset(const QString &id)
{
    if (const EqualizerPreset *preset = findPreset(id)) {
        EqualizerSettings settings = m_settings;
        settings.gainsDb = preset->gainsDb;
        settings.preampDb = preset->preampDb;
        update(settings);
    }
}

bool Equalizer::canSavePreset(const QString &name) const
{
    const QString trimmed = name.trimmed();
    if (trimmed.isEmpty()) {
        return false;
    }
    const QList<EqualizerPreset> &builtIn = builtInEqualizerPresets();
    return std::none_of(builtIn.cbegin(), builtIn.cend(), [&trimmed](const EqualizerPreset &preset) {
        return presetName(preset).compare(trimmed, Qt::CaseInsensitive) == 0;
    });
}

bool Equalizer::savePreset(const QString &name)
{
    if (!canSavePreset(name)) {
        return false;
    }
    EqualizerPreset preset;
    preset.name = name.trimmed();
    preset.id = userPresetId(preset.name);
    preset.preampDb = m_settings.preampDb;
    preset.gainsDb = m_settings.gainsDb;
    QList<EqualizerPreset> presets = m_userPresets;
    const auto same = std::find_if(presets.begin(), presets.end(), [&preset](const EqualizerPreset &other) {
        return other.id == preset.id;
    });
    if (same != presets.end()) {
        *same = preset;
    } else {
        presets.append(preset);
    }
    setUserPresets(presets);
    return true;
}

void Equalizer::deletePreset(const QString &id)
{
    QList<EqualizerPreset> presets = m_userPresets;
    const auto removed = std::remove_if(presets.begin(), presets.end(), [&id](const EqualizerPreset &preset) {
        return preset.id == id;
    });
    if (removed != presets.end()) {
        presets.erase(removed, presets.end());
        setUserPresets(presets);
    }
}

void Equalizer::setUserPresets(const QList<EqualizerPreset> &presets)
{
    if (presets == m_userPresets) {
        return;
    }
    m_userPresets = presets;
    Q_EMIT presetsChanged();
    // The current preset can change with the list.
    Q_EMIT settingsChanged();
}
} // namespace Araeplay
