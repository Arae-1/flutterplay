// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Registers the C++ types of the libraries for QML.
// The libraries do not use QML macros, so the macros are here, with the foreign type mechanism.

#include "core/library/librarymodel.h"
#include "core/library/libraryservice.h"
#include "ui/glue/annotations.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/globalshortcuts.h"
#include "ui/glue/playback.h"
#include "ui/glue/scrobbler.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"
#include "ui/glue/streamformat.h"
#include "ui/glue/trayicon.h"

#include <QJSEngine>
#include <QQmlEngine>
#include <QtQml/qqmlregistration.h>

struct SessionForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Session)
    QML_NAMED_ELEMENT(Backend)
    QML_SINGLETON

public:
    /// The application makes the session and sets it here before it loads the QML.
    inline static Araeplay::Session *instance = nullptr;

    static Araeplay::Session *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct LibraryModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::LibraryModel)
    QML_NAMED_ELEMENT(LibraryModel)
};

struct LibraryServiceForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::LibraryService)
    QML_ANONYMOUS
};

struct PlaybackForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Playback)
    QML_NAMED_ELEMENT(Player)
    QML_SINGLETON

public:
    /// The application makes the playback object and sets it here before it loads the QML.
    inline static Araeplay::Playback *instance = nullptr;

    static Araeplay::Playback *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct PlaybackControllerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlaybackController)
    QML_ANONYMOUS
};

struct EqualizerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Equalizer)
    QML_ANONYMOUS
};

struct ReplayGainForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::ReplayGain)
    QML_ANONYMOUS
};

/// The queue is not made in QML. The name gives QML the enum of the repeat modes.
struct PlayQueueModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlayQueueModel)
    QML_NAMED_ELEMENT(PlayQueue)
    QML_UNCREATABLE("The play queue belongs to the playback object.")
};

/// The play modes are not made in QML. The name gives QML the enum of the shuffle styles.
struct PlaybackModesForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlaybackModes)
    QML_NAMED_ELEMENT(PlaybackModes)
    QML_UNCREATABLE("The play modes belong to the play queue.")
};

struct AnnotationsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Annotations)
    QML_NAMED_ELEMENT(Annotations)
    QML_SINGLETON

public:
    /// The application makes the annotations object and sets it here before it loads the QML.
    inline static Araeplay::Annotations *instance = nullptr;

    static Araeplay::Annotations *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct ScrobblerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Scrobbler)
    QML_NAMED_ELEMENT(Scrobbler)
    QML_SINGLETON

public:
    /// The application makes the scrobbler and sets it here before it loads the QML.
    inline static Araeplay::Scrobbler *instance = nullptr;

    static Araeplay::Scrobbler *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct TrayIconForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::TrayIcon)
    QML_NAMED_ELEMENT(Tray)
    QML_SINGLETON

public:
    /// The application makes the tray icon and sets it here before it loads the QML.
    inline static Araeplay::TrayIcon *instance = nullptr;

    static Araeplay::TrayIcon *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct GlobalShortcutsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::GlobalShortcuts)
    QML_NAMED_ELEMENT(Shortcuts)
    QML_SINGLETON

public:
    /// The application makes the global shortcuts and sets them here before it loads the QML.
    inline static Araeplay::GlobalShortcuts *instance = nullptr;

    static Araeplay::GlobalShortcuts *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct SearchForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Search)
    QML_NAMED_ELEMENT(Search)
    QML_SINGLETON

public:
    /// The application makes the search object and sets it here before it loads the QML.
    inline static Araeplay::Search *instance = nullptr;

    static Araeplay::Search *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct AppSettingsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::AppSettings)
    QML_NAMED_ELEMENT(AppSettings)
    QML_SINGLETON

public:
    /// The application makes the settings object and sets it here before it loads the QML.
    inline static Araeplay::AppSettings *instance = nullptr;

    static Araeplay::AppSettings *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The texts about audio streams. The engine makes the object.
struct StreamFormatForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::StreamFormat)
    QML_NAMED_ELEMENT(StreamFormat)
    QML_SINGLETON
};
