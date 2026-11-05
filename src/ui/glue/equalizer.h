// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/equalizer.h"
#include "core/player/mpvplayer.h"

#include <QList>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariantList>

namespace Araeplay
{
/// The equalizer for the user interface: the settings of the bands, the presets, and the link to the player.
///
/// Each change goes to the player at once (MpvPlayer::setEqualizer()). The object does not store anything. The settings
/// object reads and writes the values through settings(), setSettings(), userPresets(), and setUserPresets().
/// The current preset is not a state of its own: it is the first preset that has the same gains and preamp as the equalizer now.
class Equalizer : public QObject
{
    Q_OBJECT
    Q_PROPERTY(bool enabled READ enabled WRITE setEnabled NOTIFY settingsChanged)
    /// The preamp in dB.
    Q_PROPERTY(double preampDb READ preampDb WRITE setPreampDb NOTIFY settingsChanged)
    /// The gain of each band in dB, from the lowest band to the highest band.
    Q_PROPERTY(QVariantList gainsDb READ gainsDb NOTIFY settingsChanged)
    /// Lower the volume by the highest boost of the curve, so that a boost does not clip.
    Q_PROPERTY(bool autoHeadroom READ autoHeadroom WRITE setAutoHeadroom NOTIFY settingsChanged)
    /// The highest boost of the curve in dB. This is how much the automatic headroom lowers the volume.
    Q_PROPERTY(double headroomDb READ headroomDb NOTIFY settingsChanged)
    /// The presets: a list of maps with "id", "name" (translated), and "builtIn". The built-in presets come first.
    Q_PROPERTY(QVariantList presets READ presets NOTIFY presetsChanged)
    /// The id of the preset that has the gains of the equalizer now. Empty when no preset has them.
    Q_PROPERTY(QString currentPreset READ currentPreset NOTIFY settingsChanged)
    /// The names of the bands (the centre frequencies, translated), from the lowest band to the highest band.
    Q_PROPERTY(QStringList bandLabels READ bandLabels CONSTANT)
    Q_PROPERTY(double minGainDb READ minGainDb CONSTANT)
    Q_PROPERTY(double maxGainDb READ maxGainDb CONSTANT)

public:
    /// The player must outlive the object.
    explicit Equalizer(MpvPlayer *player, QObject *parent = nullptr);

    bool enabled() const
    {
        return m_settings.enabled;
    }
    void setEnabled(bool enabled);
    double preampDb() const
    {
        return m_settings.preampDb;
    }
    void setPreampDb(double db);
    QVariantList gainsDb() const;
    bool autoHeadroom() const
    {
        return m_settings.autoHeadroom;
    }
    void setAutoHeadroom(bool enabled);
    double headroomDb() const
    {
        return m_settings.headroomDb();
    }
    QVariantList presets() const;
    QString currentPreset() const;
    QStringList bandLabels() const;
    double minGainDb() const
    {
        return EqualizerSettings::kMinGainDb;
    }
    double maxGainDb() const
    {
        return EqualizerSettings::kMaxGainDb;
    }

    /// Set the gain of one band in dB. A band outside the range, and a gain outside the range, are moved to the range.
    Q_INVOKABLE void setGain(int band, double db);
    /// Set the gains and the preamp of a preset. The switch on and off stays.
    Q_INVOKABLE void applyPreset(const QString &id);
    /// True when savePreset() accepts the name: it is not empty and it is not the name of a built-in preset.
    Q_INVOKABLE bool canSavePreset(const QString &name) const;
    /// Save the gains and the preamp as a user preset. A user preset with the same name is replaced.
    /// The new preset is the current preset. Return false when canSavePreset() says no.
    Q_INVOKABLE bool savePreset(const QString &name);
    /// Delete a user preset. A built-in preset cannot be deleted.
    Q_INVOKABLE void deletePreset(const QString &id);

    /// The values, for the settings object and for tests.
    const EqualizerSettings &settings() const
    {
        return m_settings;
    }
    /// Set all values at once. The values are moved to their ranges.
    void setSettings(const EqualizerSettings &settings);
    const QList<EqualizerPreset> &userPresets() const
    {
        return m_userPresets;
    }
    void setUserPresets(const QList<EqualizerPreset> &presets);

    /// The translated name of a preset.
    static QString presetName(const EqualizerPreset &preset);

Q_SIGNALS:
    void settingsChanged();
    void presetsChanged();

private:
    /// Make "settings" the values of the equalizer and tell the player and the user interface when they changed.
    void update(const EqualizerSettings &settings);
    const EqualizerPreset *findPreset(const QString &id) const;

    MpvPlayer *m_player;
    EqualizerSettings m_settings;
    QList<EqualizerPreset> m_userPresets;
};
} // namespace Araeplay
