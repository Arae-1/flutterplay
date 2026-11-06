// SPDX-License-Identifier: GPL-3.0-or-later
#include "integration/credentialstore.h"
#include "ui/glue/annotations.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/coverartimageprovider.h"
#include "ui/glue/mpris.h"
#include "ui/glue/mprisexporter.h"
#include "ui/glue/playback.h"
#include "ui/glue/scrobbler.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"
#include "ui/qmltypes.h"

#include <KAboutData>
#include <KIconTheme>
#include <KLocalizedQmlContext>
#include <KLocalizedString>

#include <QApplication>
#include <QDBusConnection>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QStandardPaths>
#include <QWindow>

#include <clocale>
#include <cstdio>

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    KLocalizedString::setApplicationDomain("araeplay");

    KAboutData aboutData(QStringLiteral("araeplay"),
                         i18nc("@title", "araeplay"),
                         QStringLiteral(ARAEPLAY_VERSION),
                         i18nc("@info", "Music player for Navidrome"),
                         KAboutLicense::GPL_V3,
                         i18nc("@info:credit", "© araeplay contributors"));
    aboutData.addAuthor(i18nc("@info:credit", "araeplay contributors"),
                        i18nc("@info:credit", "Developer"),
                        QStringLiteral("arae@local"));
    aboutData.setDesktopFileName(QStringLiteral("local.arae.araeplay"));
    KAboutData::setApplicationData(aboutData);
    QApplication::setWindowIcon(QIcon::fromTheme(QStringLiteral("multimedia-audio-player")));

    if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE")) {
        QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    }

    Araeplay::KeychainCredentialStore credentials;
    Araeplay::Session session(QStandardPaths::writableLocation(QStandardPaths::AppDataLocation),
                              QStandardPaths::writableLocation(QStandardPaths::CacheLocation),
                              &credentials);
    SessionForeign::instance = &session;

    // mpv needs the numeric locale "C". Qt sets the locale of the environment when the application starts.
    std::setlocale(LC_NUMERIC, "C");
    Araeplay::Playback playback(&session);
    QString playerError;
    if (!playback.initialize({}, &playerError)) {
        std::fprintf(stderr, "%s\n", qPrintable(i18nc("@info", "The audio player cannot start: %1", playerError)));
        return 1;
    }
    PlaybackForeign::instance = &playback;
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &playback, &Araeplay::Playback::shutdown);

    Araeplay::Search search(&session);
    SearchForeign::instance = &search;

    Araeplay::Annotations annotations(&session, &playback, &search);
    AnnotationsForeign::instance = &annotations;

    Araeplay::Scrobbler scrobbler(&session, &playback);
    ScrobblerForeign::instance = &scrobbler;

    Araeplay::AppSettings settings(KSharedConfig::openConfig());
    AppSettingsForeign::instance = &settings;
    settings.bindPlayback(playback.controller());
    settings.bindEqualizer(playback.equalizer());
    settings.bindReplayGain(playback.replayGain());
    settings.bindStreaming(&playback);
    settings.bindQueue(&playback);
    settings.bindScrobbler(&scrobbler);

    QQmlApplicationEngine engine;
    engine.addImageProvider(QStringLiteral("cover"), new Araeplay::CoverArtImageProvider(&session));
    KLocalization::setupLocalizedContext(&engine);
    // A QML error at load time ends the program with an error code and the message of the engine.
    QObject::connect(
        &engine,
        &QQmlApplicationEngine::objectCreationFailed,
        &app,
        []() {
            QCoreApplication::exit(-1);
        },
        Qt::QueuedConnection);
    engine.loadFromModule("local.arae.araeplay.app", "Main");

    // The media player interface for the desktop. When the bus or the name is not available, the player runs without it.
    Araeplay::Mpris mpris(&playback, &session);
    Araeplay::MprisExporter mprisExporter(&mpris, QDBusConnection::sessionBus());
    QString mprisError;
    if (!mprisExporter.start(&mprisError)) {
        qWarning().noquote() << "The player runs without MPRIS:" << mprisError;
    }
    QObject::connect(&mpris, &Araeplay::Mpris::quitRequested, &app, &QCoreApplication::quit);
    QObject::connect(&mpris, &Araeplay::Mpris::raiseRequested, &app, [&engine]() {
        // The application has one main window. It is the only root object. A Wayland compositor may refuse to raise a window,
        // so the window also asks for the focus.
        for (QObject *root : engine.rootObjects()) {
            if (auto *window = qobject_cast<QWindow *>(root)) {
                if (window->windowStates() & Qt::WindowMinimized) {
                    window->showNormal();
                } else {
                    window->show();
                }
                window->raise();
                window->requestActivate();
            }
        }
    });

    session.start();
    return app.exec();
}
