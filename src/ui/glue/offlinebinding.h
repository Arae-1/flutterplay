// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/offline/offlinemanager.h"

#include <QObject>

namespace Araeplay
{
class AppSettings;
class Session;

/// Connects the offline cache to the rest of the application.
///
/// - The server: a change of the library of the session gives the manager the new library, client, and profile.
/// - The settings: the manager gets the stored settings at the start and after each change. A new folder that the manager chose
///   (after a move of the files) is stored at once.
/// - The sync of the pins runs after each sync of the library, because it compares the update times of the library cache.
///   It does not run while the user has not chosen a folder.
/// - The downloader starts once, here.
/// - The offline mode: the manager is allowed to use the network only while the application is online. The choice of the user for offline
///   mode is stored, and the stored choice is the state at the start. The lyrics service looks up lyrics on a server only while online.
///
/// The session, the manager, the lyrics service, and the settings must outlive this object.
class OfflineBinding : public QObject
{
    Q_OBJECT

public:
    OfflineBinding(Session *session, OfflineManager *manager, LyricsService *lyrics, AppSettings *settings, QObject *parent = nullptr);

private:
    void bindServer();
    void applySettings();
    void applyMode();
    void syncPins();

    Session *m_session;
    OfflineManager *m_manager;
    LyricsService *m_lyrics;
    AppSettings *m_settings;
};
} // namespace Araeplay
