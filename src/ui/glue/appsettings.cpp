// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/appsettings.h"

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
} // namespace

AppSettings::AppSettings(KSharedConfig::Ptr config, QObject *parent)
    : QObject(parent)
    , m_config(std::move(config))
    , m_sidePanel(m_config, QStringLiteral("SidePanel"))
    , m_sidePanelVisible(m_sidePanel.readEntry(kVisibleKey, false))
    , m_sidePanelModule(m_sidePanel.readEntry(kModuleKey, QString()))
{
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
