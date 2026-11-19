// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/appsettings.h"

#include "ui/glue/playback.h"

#include <algorithm>

namespace Araeplay
{
namespace
{
const QString kVisibleKey = QStringLiteral("Visible");
const QString kModuleKey = QStringLiteral("Module");
const QString kColumnWidthsGroup = QStringLiteral("ColumnWidths");
const QString kSortGroup = QStringLiteral("Sort");
const QString kQueueClockTimesKey = QStringLiteral("QueueClockTimes");
const QString kGeneralGroup = QStringLiteral("General");
const QString kCloseToTrayKey = QStringLiteral("CloseToTray");
const QString kArtistImagesKey = QStringLiteral("ArtistImages");
const QString kArtistInfoKey = QStringLiteral("ArtistInfo");
const QString kDynamicThemeKey = QStringLiteral("DynamicTheme");
const QString kPlaybackGroup = QStringLiteral("Playback");
const QString kVolumeKey = QStringLiteral("Volume");
const QString kSpeedKey = QStringLiteral("Speed");
const QString kPitchCorrectionKey = QStringLiteral("PitchCorrection");
const QString kShuffleKey = QStringLiteral("Shuffle");
const QString kRepeatKey = QStringLiteral("Repeat");
const QString kShuffleStyleKey = QStringLiteral("ShuffleStyle");
const QString kAutoContinueKey = QStringLiteral("AutoContinue");
const QString kRepeatCountKey = QStringLiteral("RepeatCount");
const QString kNotifyOnSongChangeKey = QStringLiteral("NotifyOnSongChange");
const QString kNotifyGroupEventsKey = QStringLiteral("NotifyGroupEvents");
const QString kMiniPlayerGroup = QStringLiteral("MiniPlayer");
const QString kMiniPlayerOpenKey = QStringLiteral("Open");
const QString kMiniPlayerKeepOnTopKey = QStringLiteral("KeepOnTop");
const QString kMiniPlayerWidthKey = QStringLiteral("Width");
const QString kMiniPlayerXKey = QStringLiteral("X");
const QString kMiniPlayerYKey = QStringLiteral("Y");
const QString kLyricsGroup = QStringLiteral("Lyrics");
const QString kLyricsLookupKey = QStringLiteral("LookupOnLrclib");
const QString kScrobbleGroup = QStringLiteral("Scrobbling");
const QString kScrobbleEnabledKey = QStringLiteral("Enabled");
const QString kPrivateModeKey = QStringLiteral("PrivateMode");
const QString kStreamingGroup = QStringLiteral("Streaming");
const QString kMaxBitRateKey = QStringLiteral("MaxBitRate");
const QString kAudioGroup = QStringLiteral("Audio");
const QString kCrossfadeSecondsKey = QStringLiteral("CrossfadeSeconds");
const QString kOfflineGroup = QStringLiteral("Offline");
const QString kStorageDirectoryKey = QStringLiteral("StorageDirectory");
const QString kQualityKey = QStringLiteral("Quality");
const QString kStorageChosenKey = QStringLiteral("StorageChosen");
const QString kManualOfflineKey = QStringLiteral("ManualOffline");
const QString kGroupGroup = QStringLiteral("Group");
const QString kLatencyOffsetKey = QStringLiteral("LatencyOffsetMs");
const QString kQueueGroup = QStringLiteral("Queue");
const QString kRestoreKey = QStringLiteral("Restore");
const QString kWriteIntervalKey = QStringLiteral("WriteInterval");
const QString kEqualizerGroup = QStringLiteral("Equalizer");
const QString kEnabledKey = QStringLiteral("Enabled");
const QString kAutoHeadroomKey = QStringLiteral("AutoHeadroom");
const QString kPreampKey = QStringLiteral("Preamp");
const QString kGainsKey = QStringLiteral("Gains");
const QString kNameKey = QStringLiteral("Name");
const QString kPresetGroupPrefix = QStringLiteral("Preset");
const QString kReplayGainGroup = QStringLiteral("ReplayGain");
const QString kModeKey = QStringLiteral("Mode");
const QString kFallbackKey = QStringLiteral("Fallback");
const QString kPreventClippingKey = QStringLiteral("PreventClipping");
/// The time between the last change of an audio option and the write of the file.
constexpr int kAudioWriteDelayMs = 500;

/// The names of the ReplayGain modes in the file. The names stay the same when the order of the enumeration changes.
const QList<std::pair<ReplayGainSettings::Mode, QString>> kReplayGainModeNames = {
    {ReplayGainSettings::Mode::Off, QStringLiteral("off")},
    {ReplayGainSettings::Mode::Track, QStringLiteral("track")},
    {ReplayGainSettings::Mode::Album, QStringLiteral("album")},
    {ReplayGainSettings::Mode::Auto, QStringLiteral("auto")},
};

QString replayGainModeName(ReplayGainSettings::Mode mode)
{
    for (const auto &entry : kReplayGainModeNames) {
        if (entry.first == mode) {
            return entry.second;
        }
    }
    return kReplayGainModeNames.first().second;
}

/// The mode of a stored name. A name that is not known gives the mode Off.
ReplayGainSettings::Mode replayGainModeFromName(const QString &name)
{
    for (const auto &entry : kReplayGainModeNames) {
        if (entry.second == name) {
            return entry.first;
        }
    }
    return ReplayGainSettings::Mode::Off;
}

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
    , m_queueClockTimes(m_sidePanel.readEntry(kQueueClockTimesKey, false))
    , m_closeToTray(KConfigGroup(m_config, kGeneralGroup).readEntry(kCloseToTrayKey, false))
    , m_artistImages(KConfigGroup(m_config, kGeneralGroup).readEntry(kArtistImagesKey, false))
    , m_artistInfo(KConfigGroup(m_config, kGeneralGroup).readEntry(kArtistInfoKey, false))
    , m_dynamicTheme(KConfigGroup(m_config, kGeneralGroup).readEntry(kDynamicThemeKey, false))
    , m_notifyOnSongChange(KConfigGroup(m_config, kPlaybackGroup).readEntry(kNotifyOnSongChangeKey, true))
    , m_notifyGroupEvents(KConfigGroup(m_config, kPlaybackGroup).readEntry(kNotifyGroupEventsKey, true))
    , m_miniPlayerOpen(KConfigGroup(m_config, kMiniPlayerGroup).readEntry(kMiniPlayerOpenKey, false))
    , m_miniPlayerKeepOnTop(KConfigGroup(m_config, kMiniPlayerGroup).readEntry(kMiniPlayerKeepOnTopKey, false))
    , m_miniPlayerWidth(std::max(0, KConfigGroup(m_config, kMiniPlayerGroup).readEntry(kMiniPlayerWidthKey, 0)))
    , m_miniPlayerHasPosition(KConfigGroup(m_config, kMiniPlayerGroup).hasKey(kMiniPlayerXKey) && KConfigGroup(m_config, kMiniPlayerGroup).hasKey(kMiniPlayerYKey))
{
    const KConfigGroup sortGroup(m_config, kSortGroup);
    for (const SortList list : {SortList::Albums, SortList::Artists, SortList::Songs, SortList::Playlists, SortList::History}) {
        const QString name = sortListName(list);
        m_sorts[static_cast<int>(list)] = {sortGroup.readEntry(name + QStringLiteral("Field"), QString()), sortGroup.readEntry(name + QStringLiteral("Descending"), false)};
    }
    if (m_miniPlayerHasPosition) {
        const KConfigGroup stored(m_config, kMiniPlayerGroup);
        m_miniPlayerPosition = QPoint(stored.readEntry(kMiniPlayerXKey, 0), stored.readEntry(kMiniPlayerYKey, 0));
    }
    m_writeTimer.setSingleShot(true);
    m_writeTimer.setInterval(kAudioWriteDelayMs);
    connect(&m_writeTimer, &QTimer::timeout, this, &AppSettings::writePending);
}

AppSettings::~AppSettings()
{
    // A change that is not written yet must not get lost.
    m_writeTimer.stop();
    writePending();
}

void AppSettings::writePending()
{
    if (m_equalizerPending) {
        m_equalizerPending = false;
        writeEqualizer();
    }
    if (m_replayGainPending) {
        m_replayGainPending = false;
        writeReplayGain();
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

    // The list of groups has no fixed order. The presets keep the order of their numbers.
    QStringList presetGroups;
    for (const QString &name : stored.groupList()) {
        if (name.startsWith(kPresetGroupPrefix)) {
            presetGroups.append(name);
        }
    }
    std::sort(presetGroups.begin(), presetGroups.end(), [](const QString &first, const QString &second) {
        return first.mid(kPresetGroupPrefix.size()).toInt() < second.mid(kPresetGroupPrefix.size()).toInt();
    });
    QList<EqualizerPreset> presets;
    for (const QString &name : presetGroups) {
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
    const auto schedule = [this]() {
        m_equalizerPending = true;
        m_writeTimer.start();
    };
    connect(equalizer, &Equalizer::settingsChanged, this, schedule);
    connect(equalizer, &Equalizer::presetsChanged, this, schedule);
}

void AppSettings::writeReplayGain()
{
    KConfigGroup group(m_config, kReplayGainGroup);
    const ReplayGainSettings &settings = m_replayGain->settings();
    group.writeEntry(kModeKey, replayGainModeName(settings.mode));
    group.writeEntry(kPreampKey, settings.preampDb);
    group.writeEntry(kFallbackKey, settings.fallbackDb);
    group.writeEntry(kPreventClippingKey, settings.preventClipping);
    m_config->sync();
}

void AppSettings::bindReplayGain(ReplayGain *replayGain)
{
    m_replayGain = replayGain;
    const KConfigGroup stored(m_config, kReplayGainGroup);
    ReplayGainSettings settings;
    if (stored.hasKey(kModeKey)) {
        settings.mode = replayGainModeFromName(stored.readEntry(kModeKey, QString()));
    }
    settings.preampDb = stored.readEntry(kPreampKey, settings.preampDb);
    settings.fallbackDb = stored.readEntry(kFallbackKey, settings.fallbackDb);
    settings.preventClipping = stored.readEntry(kPreventClippingKey, settings.preventClipping);
    replayGain->setSettings(settings);

    connect(replayGain, &ReplayGain::settingsChanged, this, [this]() {
        m_replayGainPending = true;
        m_writeTimer.start();
    });
}

void AppSettings::bindQueue(Playback *playback)
{
    m_playback = playback;
    const KConfigGroup stored(m_config, kQueueGroup);
    playback->setRestoreQueue(stored.readEntry(kRestoreKey, true));
    playback->setQueueWriteInterval(stored.readEntry(kWriteIntervalKey, Playback::kDefaultQueueWriteInterval)); // A value that is not allowed leaves the default.

    connect(playback, &Playback::restoreQueueChanged, this, [this, playback]() {
        KConfigGroup group(m_config, kQueueGroup);
        group.writeEntry(kRestoreKey, playback->restoreQueue());
        m_config->sync();
    });
    connect(playback, &Playback::queueWriteIntervalChanged, this, [this, playback]() {
        KConfigGroup group(m_config, kQueueGroup);
        group.writeEntry(kWriteIntervalKey, playback->queueWriteInterval());
        m_config->sync();
    });
}

void AppSettings::resetGeneral()
{
    m_playback->setRestoreQueue(true);
    setCloseToTray(false);
    setArtistImages(false);
    setArtistInfo(false);
    setDynamicTheme(false);
}

void AppSettings::resetPlayback()
{
    m_scrobbler->setEnabled(true);
    m_scrobbler->setPrivateMode(false);
    m_lyrics->setLookupOnLrclib(false);
    setNotifyOnSongChange(true);
    setNotifyGroupEvents(true);
    m_playback->setQueueWriteInterval(Playback::kDefaultQueueWriteInterval);
}

void AppSettings::resetAudio()
{
    m_playback->setMaxStreamBitRate(0);
    m_playback->setCrossfadeSeconds(0);
    m_replayGain->setSettings(ReplayGainSettings());
}

OfflineSettings AppSettings::offlineSettings() const
{
    const KConfigGroup stored(m_config, kOfflineGroup);
    return OfflineSettings::fromStored(stored.readEntry(kStorageDirectoryKey, QString()),
                                       stored.readEntry(kQualityKey, QString()),
                                       stored.readEntry(kStorageChosenKey, false));
}

void AppSettings::setOfflineSettings(const OfflineSettings &settings)
{
    const OfflineSettings clean = OfflineSettings::fromStored(settings.storageDirectory, settings.quality.key(), settings.storageChosen);
    const OfflineSettings current = offlineSettings();
    if (clean.storageDirectory == current.storageDirectory && clean.quality == current.quality && clean.storageChosen == current.storageChosen) {
        return;
    }
    KConfigGroup group(m_config, kOfflineGroup);
    group.writeEntry(kStorageDirectoryKey, clean.storageDirectory);
    group.writeEntry(kQualityKey, clean.quality.key());
    group.writeEntry(kStorageChosenKey, clean.storageChosen);
    m_config->sync();
    Q_EMIT offlineSettingsChanged();
}

bool AppSettings::manualOffline() const
{
    return KConfigGroup(m_config, kOfflineGroup).readEntry(kManualOfflineKey, false);
}

void AppSettings::setManualOffline(bool manual)
{
    if (manual == manualOffline()) {
        return;
    }
    KConfigGroup group(m_config, kOfflineGroup);
    group.writeEntry(kManualOfflineKey, manual);
    m_config->sync();
}

void AppSettings::bindGroup(GroupPlayback *group)
{
    const KConfigGroup stored(m_config, kGroupGroup);
    group->setLatencyOffsetMs(stored.readEntry(kLatencyOffsetKey, 0));

    connect(group, &GroupPlayback::latencyOffsetMsChanged, this, [this, group]() {
        KConfigGroup config(m_config, kGroupGroup);
        config.writeEntry(kLatencyOffsetKey, group->latencyOffsetMs());
        m_config->sync();
    });
}

void AppSettings::bindStreaming(Playback *playback)
{
    m_playback = playback;
    const KConfigGroup stored(m_config, kStreamingGroup);
    playback->setMaxStreamBitRate(stored.readEntry(kMaxBitRateKey, 0)); // A value that is not allowed leaves the default.

    const KConfigGroup audioStored(m_config, kAudioGroup);
    playback->setCrossfadeSeconds(audioStored.readEntry(kCrossfadeSecondsKey, 0));

    connect(playback, &Playback::maxStreamBitRateChanged, this, [this, playback]() {
        KConfigGroup group(m_config, kStreamingGroup);
        group.writeEntry(kMaxBitRateKey, playback->maxStreamBitRate());
        m_config->sync();
    });
    connect(playback, &Playback::crossfadeSecondsChanged, this, [this, playback]() {
        KConfigGroup group(m_config, kAudioGroup);
        group.writeEntry(kCrossfadeSecondsKey, playback->crossfadeSeconds());
        m_config->sync();
    });
}

void AppSettings::bindScrobbler(Scrobbler *scrobbler)
{
    m_scrobbler = scrobbler;
    const KConfigGroup stored(m_config, kScrobbleGroup);
    scrobbler->setEnabled(stored.readEntry(kScrobbleEnabledKey, true));
    scrobbler->setPrivateMode(stored.readEntry(kPrivateModeKey, false));

    const auto write = [this](const QString &key, bool value) {
        KConfigGroup group(m_config, kScrobbleGroup);
        group.writeEntry(key, value);
        m_config->sync();
    };
    connect(scrobbler, &Scrobbler::enabledChanged, this, [=]() {
        write(kScrobbleEnabledKey, scrobbler->isEnabled());
    });
    connect(scrobbler, &Scrobbler::privateModeChanged, this, [=]() {
        write(kPrivateModeKey, scrobbler->isPrivateMode());
    });
}

void AppSettings::bindLyrics(LyricsController *lyrics)
{
    m_lyrics = lyrics;
    lyrics->setLookupOnLrclib(KConfigGroup(m_config, kLyricsGroup).readEntry(kLyricsLookupKey, false));

    connect(lyrics, &LyricsController::lookupOnLrclibChanged, this, [this, lyrics]() {
        KConfigGroup group(m_config, kLyricsGroup);
        group.writeEntry(kLyricsLookupKey, lyrics->lookupOnLrclib());
        m_config->sync();
    });
}

void AppSettings::bindPlayback(PlaybackController *controller)
{
    PlayQueueModel *queue = controller->queue();
    PlaybackModes *modes = queue->modes();
    const KConfigGroup stored(m_config, kPlaybackGroup);

    controller->setVolume(stored.readEntry(kVolumeKey, controller->volume()));
    controller->setSpeed(stored.readEntry(kSpeedKey, controller->speed()));
    controller->setPitchCorrection(stored.readEntry(kPitchCorrectionKey, controller->pitchCorrection()));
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
    connect(controller, &PlaybackController::speedChanged, this, [=]() {
        write(kSpeedKey, controller->speed());
    });
    connect(controller, &PlaybackController::pitchCorrectionChanged, this, [=]() {
        write(kPitchCorrectionKey, controller->pitchCorrection());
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

int AppSettings::columnWidth(const QString &name) const
{
    return qMax(0, KConfigGroup(m_config, kColumnWidthsGroup).readEntry(name, 0));
}

void AppSettings::setColumnWidth(const QString &name, int width)
{
    width = qMax(0, width);
    if (name.isEmpty() || columnWidth(name) == width) {
        return;
    }
    KConfigGroup group(m_config, kColumnWidthsGroup);
    if (width > 0) {
        group.writeEntry(name, width);
    } else {
        group.deleteEntry(name);
    }
    m_config->sync();
    Q_EMIT columnWidthChanged(name);
}

void AppSettings::setSort(SortList list, const SortSpec &sort)
{
    SortSpec &current = m_sorts[static_cast<int>(list)];
    if (current == sort) {
        return;
    }
    current = sort;
    KConfigGroup group(m_config, kSortGroup);
    const QString name = sortListName(list);
    group.writeEntry(name + QStringLiteral("Field"), sort.field);
    group.writeEntry(name + QStringLiteral("Descending"), sort.descending);
    m_config->sync();
    switch (list) {
    case SortList::Albums:
        Q_EMIT albumsSortChanged();
        break;
    case SortList::Artists:
        Q_EMIT artistsSortChanged();
        break;
    case SortList::Songs:
        Q_EMIT songsSortChanged();
        break;
    case SortList::Playlists:
        Q_EMIT playlistsSortChanged();
        break;
    case SortList::History:
        Q_EMIT historySortChanged();
        break;
    }
}

void AppSettings::setQueueClockTimes(bool enabled)
{
    if (m_queueClockTimes != enabled) {
        m_queueClockTimes = enabled;
        m_sidePanel.writeEntry(kQueueClockTimesKey, enabled);
        m_config->sync();
        Q_EMIT queueClockTimesChanged();
    }
}

void AppSettings::setCloseToTray(bool enabled)
{
    if (m_closeToTray != enabled) {
        m_closeToTray = enabled;
        KConfigGroup(m_config, kGeneralGroup).writeEntry(kCloseToTrayKey, enabled);
        m_config->sync();
        Q_EMIT closeToTrayChanged();
    }
}

void AppSettings::setArtistImages(bool enabled)
{
    if (m_artistImages != enabled) {
        m_artistImages = enabled;
        KConfigGroup(m_config, kGeneralGroup).writeEntry(kArtistImagesKey, enabled);
        m_config->sync();
        Q_EMIT artistImagesChanged();
    }
}

void AppSettings::setArtistInfo(bool enabled)
{
    if (m_artistInfo != enabled) {
        m_artistInfo = enabled;
        KConfigGroup(m_config, kGeneralGroup).writeEntry(kArtistInfoKey, enabled);
        m_config->sync();
        Q_EMIT artistInfoChanged();
    }
}

void AppSettings::setDynamicTheme(bool enabled)
{
    if (m_dynamicTheme != enabled) {
        m_dynamicTheme = enabled;
        KConfigGroup(m_config, kGeneralGroup).writeEntry(kDynamicThemeKey, enabled);
        m_config->sync();
        Q_EMIT dynamicThemeChanged();
    }
}

void AppSettings::setNotifyOnSongChange(bool enabled)
{
    if (m_notifyOnSongChange != enabled) {
        m_notifyOnSongChange = enabled;
        KConfigGroup(m_config, kPlaybackGroup).writeEntry(kNotifyOnSongChangeKey, enabled);
        m_config->sync();
        Q_EMIT notifyOnSongChangeChanged();
    }
}

void AppSettings::setNotifyGroupEvents(bool enabled)
{
    if (m_notifyGroupEvents != enabled) {
        m_notifyGroupEvents = enabled;
        KConfigGroup(m_config, kPlaybackGroup).writeEntry(kNotifyGroupEventsKey, enabled);
        m_config->sync();
        Q_EMIT notifyGroupEventsChanged();
    }
}

void AppSettings::setMiniPlayerOpen(bool open)
{
    if (m_miniPlayerOpen != open) {
        m_miniPlayerOpen = open;
        KConfigGroup(m_config, kMiniPlayerGroup).writeEntry(kMiniPlayerOpenKey, open);
        m_config->sync();
        Q_EMIT miniPlayerOpenChanged();
    }
}

void AppSettings::setMiniPlayerKeepOnTop(bool enabled)
{
    if (m_miniPlayerKeepOnTop != enabled) {
        m_miniPlayerKeepOnTop = enabled;
        KConfigGroup(m_config, kMiniPlayerGroup).writeEntry(kMiniPlayerKeepOnTopKey, enabled);
        m_config->sync();
        Q_EMIT miniPlayerKeepOnTopChanged();
    }
}

void AppSettings::setMiniPlayerWidth(int width)
{
    width = std::max(0, width);
    if (m_miniPlayerWidth != width) {
        m_miniPlayerWidth = width;
        KConfigGroup(m_config, kMiniPlayerGroup).writeEntry(kMiniPlayerWidthKey, width);
        m_config->sync();
        Q_EMIT miniPlayerWidthChanged();
    }
}

void AppSettings::setMiniPlayerPosition(const QPoint &position)
{
    if (!m_miniPlayerHasPosition || m_miniPlayerPosition != position) {
        m_miniPlayerHasPosition = true;
        m_miniPlayerPosition = position;
        KConfigGroup group(m_config, kMiniPlayerGroup);
        group.writeEntry(kMiniPlayerXKey, position.x());
        group.writeEntry(kMiniPlayerYKey, position.y());
        m_config->sync();
        Q_EMIT miniPlayerPositionChanged();
    }
}
} // namespace Araeplay
