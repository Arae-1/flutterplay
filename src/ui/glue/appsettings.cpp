// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/appsettings.h"

#include <algorithm>

namespace Araeplay
{
namespace
{
const QString kVisibleKey = QStringLiteral("Visible");
const QString kModuleKey = QStringLiteral("Module");
const QString kPlaybackGroup = QStringLiteral("Playback");
const QString kVolumeKey = QStringLiteral("Volume");
const QString kShuffleKey = QStringLiteral("Shuffle");
const QString kRepeatKey = QStringLiteral("Repeat");
const QString kShuffleStyleKey = QStringLiteral("ShuffleStyle");
const QString kAutoContinueKey = QStringLiteral("AutoContinue");
const QString kRepeatCountKey = QStringLiteral("RepeatCount");
const QString kEqualizerGroup = QStringLiteral("Equalizer");
const QString kEnabledKey = QStringLiteral("Enabled");
const QString kAutoHeadroomKey = QStringLiteral("AutoHeadroom");
const QString kPreampKey = QStringLiteral("Preamp");
const QString kGainsKey = QStringLiteral("Gains");
const QString kNameKey = QStringLiteral("Name");
const QString kPresetGroupPrefix = QStringLiteral("Preset");
/// The time between the last change of the equalizer and the write of the file.
constexpr int kEqualizerWriteDelayMs = 500;

QStringList gainsToStrings(const std::array<double, EqualizerSettings::kBands> &gains)
{
    QStringList result;
    for (double gain : gains) {
        result.append(QString::number(gain, 'f', 2));
    }
    return result;
}

/// The gains of a stored list. A list with a wrong length gives flat gains.
std::array<double, EqualizerSettings::kBands> gainsFromStrings(const QStringList &strings)
{
    std::array<double, EqualizerSettings::kBands> gains{};
    if (strings.size() == EqualizerSettings::kBands) {
        for (int band = 0; band < EqualizerSettings::kBands; ++band) {
            gains[band] = std::clamp(strings[band].toDouble(), EqualizerSettings::kMinGainDb, EqualizerSettings::kMaxGainDb);
        }
    }
    return gains;
}
} // namespace

AppSettings::AppSettings(KSharedConfig::Ptr config, QObject *parent)
    : QObject(parent)
    , m_config(std::move(config))
    , m_sidePanel(m_config, QStringLiteral("SidePanel"))
    , m_sidePanelVisible(m_sidePanel.readEntry(kVisibleKey, false))
    , m_sidePanelModule(m_sidePanel.readEntry(kModuleKey, QString()))
{
    m_equalizerTimer.setSingleShot(true);
    m_equalizerTimer.setInterval(kEqualizerWriteDelayMs);
}

AppSettings::~AppSettings()
{
    // A change that is not written yet must not get lost.
    if (m_equalizerTimer.isActive()) {
        m_equalizerTimer.stop();
        writeEqualizer();
    }
}

void AppSettings::writeEqualizer()
{
    KConfigGroup group(m_config, kEqualizerGroup);
    const EqualizerSettings &settings = m_equalizer->settings();
    group.writeEntry(kEnabledKey, settings.enabled);
    group.writeEntry(kAutoHeadroomKey, settings.autoHeadroom);
    group.writeEntry(kPreampKey, settings.preampDb);
    group.writeEntry(kGainsKey, gainsToStrings(settings.gainsDb));
    for (const QString &name : group.groupList()) {
        if (name.startsWith(kPresetGroupPrefix)) {
            group.deleteGroup(name);
        }
    }
    int index = 0;
    for (const EqualizerPreset &preset : m_equalizer->userPresets()) {
        KConfigGroup presetGroup = group.group(kPresetGroupPrefix + QString::number(index++));
        presetGroup.writeEntry(kNameKey, preset.name);
        presetGroup.writeEntry(kPreampKey, preset.preampDb);
        presetGroup.writeEntry(kGainsKey, gainsToStrings(preset.gainsDb));
    }
    m_config->sync();
}

void AppSettings::bindEqualizer(Equalizer *equalizer)
{
    m_equalizer = equalizer;
    KConfigGroup stored(m_config, kEqualizerGroup);

    QList<EqualizerPreset> presets;
    for (const QString &name : stored.groupList()) {
        if (!name.startsWith(kPresetGroupPrefix)) {
            continue;
        }
        const KConfigGroup group = stored.group(name);
        EqualizerPreset preset;
        preset.name = group.readEntry(kNameKey, QString()).trimmed();
        if (preset.name.isEmpty() || !equalizer->canSavePreset(preset.name)) {
            continue; // A preset needs a name that the user can type again.
        }
        preset.id = QStringLiteral("user:") + preset.name;
        preset.preampDb = std::clamp(group.readEntry(kPreampKey, 0.0), EqualizerSettings::kMinPreampDb, EqualizerSettings::kMaxPreampDb);
        preset.gainsDb = gainsFromStrings(group.readEntry(kGainsKey, QStringList()));
        const bool duplicate = std::any_of(presets.cbegin(), presets.cend(), [&preset](const EqualizerPreset &other) {
            return other.id == preset.id;
        });
        if (!duplicate) {
            presets.append(preset);
        }
    }
    equalizer->setUserPresets(presets);

    EqualizerSettings settings;
    settings.enabled = stored.readEntry(kEnabledKey, false);
    settings.autoHeadroom = stored.readEntry(kAutoHeadroomKey, true);
    settings.preampDb = stored.readEntry(kPreampKey, 0.0);
    settings.gainsDb = gainsFromStrings(stored.readEntry(kGainsKey, QStringList()));
    equalizer->setSettings(settings);

    // The objects are set up. From here on, each change goes to the file, after a short delay.
    connect(&m_equalizerTimer, &QTimer::timeout, this, &AppSettings::writeEqualizer);
    const auto schedule = [this]() {
        m_equalizerTimer.start();
    };
    connect(equalizer, &Equalizer::settingsChanged, this, schedule);
    connect(equalizer, &Equalizer::presetsChanged, this, schedule);
}

void AppSettings::bindPlayback(PlaybackController *controller)
{
    PlayQueueModel *queue = controller->queue();
    PlaybackModes *modes = queue->modes();
    const KConfigGroup stored(m_config, kPlaybackGroup);

    controller->setVolume(stored.readEntry(kVolumeKey, controller->volume()));
    queue->setShuffle(stored.readEntry(kShuffleKey, false));
    queue->setRepeat(stored.readEntry(kRepeatKey, static_cast<int>(PlayQueueModel::RepeatOff)) == PlayQueueModel::RepeatAll ? PlayQueueModel::RepeatAll : PlayQueueModel::RepeatOff);
    const int style = stored.readEntry(kShuffleStyleKey, static_cast<int>(PlaybackModes::ShuffleRandom));
    if (style >= PlaybackModes::ShuffleRandom && style <= PlaybackModes::ShuffleWeighted) {
        modes->setShuffleStyle(static_cast<PlaybackModes::ShuffleStyle>(style));
    }
    modes->setAutoContinue(stored.readEntry(kAutoContinueKey, false));
    modes->setRepeatCount(stored.readEntry(kRepeatCountKey, modes->repeatCount()));

    // The objects are set up. From here on, each change goes to the file.
    const auto write = [this](const QString &key, const auto &value) {
        KConfigGroup group(m_config, kPlaybackGroup);
        group.writeEntry(key, value);
        m_config->sync();
    };
    connect(controller, &PlaybackController::volumeChanged, this, [=]() {
        write(kVolumeKey, controller->volume());
    });
    connect(queue, &PlayQueueModel::shuffleChanged, this, [=]() {
        write(kShuffleKey, queue->shuffle());
    });
    connect(queue, &PlayQueueModel::repeatChanged, this, [=]() {
        write(kRepeatKey, static_cast<int>(queue->repeat() == PlayQueueModel::RepeatAll ? PlayQueueModel::RepeatAll : PlayQueueModel::RepeatOff));
    });
    connect(modes, &PlaybackModes::shuffleStyleChanged, this, [=]() {
        write(kShuffleStyleKey, static_cast<int>(modes->shuffleStyle()));
    });
    connect(modes, &PlaybackModes::autoContinueChanged, this, [=]() {
        write(kAutoContinueKey, modes->autoContinue());
    });
    connect(modes, &PlaybackModes::repeatCountChanged, this, [=]() {
        write(kRepeatCountKey, modes->repeatCount());
    });
}

void AppSettings::setSidePanelVisible(bool visible)
{
    if (m_sidePanelVisible != visible) {
        m_sidePanelVisible = visible;
        m_sidePanel.writeEntry(kVisibleKey, visible);
        m_config->sync();
        Q_EMIT sidePanelVisibleChanged();
    }
}

void AppSettings::setSidePanelModule(const QString &id)
{
    if (m_sidePanelModule != id) {
        m_sidePanelModule = id;
        m_sidePanel.writeEntry(kModuleKey, id);
        m_config->sync();
        Q_EMIT sidePanelModuleChanged();
    }
}
} // namespace Araeplay
