// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/offlinebinding.h"

#include "ui/glue/appsettings.h"
#include "ui/glue/session.h"

namespace Araeplay
{
OfflineBinding::OfflineBinding(Session *session, OfflineManager *manager, LyricsService *lyrics, AppSettings *settings, QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_manager(manager)
    , m_lyrics(lyrics)
    , m_settings(settings)
{
    connect(m_session, &Session::libraryChanged, this, &OfflineBinding::bindServer);
    connect(m_session, &Session::syncFinished, this, &OfflineBinding::syncPins);
    connect(m_settings, &AppSettings::offlineSettingsChanged, this, &OfflineBinding::applySettings);
    // The manager calls this while it holds the new folder. The settings keep the folder for the next start.
    connect(m_manager, &OfflineManager::settingsChanged, m_settings, &AppSettings::setOfflineSettings);

    // The state of the offline mode is the stored choice at the start. The signals are connected before, so the manager and the lyrics
    // service follow the first state too.
    OfflineMode *mode = m_session->offlineMode();
    connect(mode, &OfflineMode::stateChanged, this, &OfflineBinding::applyMode);
    connect(mode, &OfflineMode::manualOfflineChanged, m_settings, &AppSettings::setManualOffline);
    mode->setManualOffline(m_settings->manualOffline());

    applySettings();
    bindServer();
    applyMode();
    m_manager->start();
}

void OfflineBinding::applyMode()
{
    const bool offline = m_session->offlineMode()->isOffline();
    m_manager->setAllowed(!offline);
    if (m_lyrics) {
        m_lyrics->setOffline(offline);
    }
}

void OfflineBinding::bindServer()
{
    // The cover cache is new for each server. It looks for the offline cover files first.
    if (CoverArtCache *covers = m_session->coverArtCache()) {
        OfflineLocalFiles *files = m_manager->localFiles();
        covers->setOfflineCovers([files](const QString &coverArtId) {
            return files->coverPath(coverArtId);
        });
    }
    m_manager->setServer(m_session->library(), m_session->subsonic(), m_lyrics, m_session->profileId());
}

void OfflineBinding::applySettings()
{
    m_manager->setSettings(m_settings->offlineSettings(), m_session->dataDirectory());
}

void OfflineBinding::syncPins()
{
    if (m_manager->storageChosen()) {
        m_manager->sync();
    }
}
} // namespace Araeplay
