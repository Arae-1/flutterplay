// SPDX-License-Identifier: GPL-3.0-or-later
#include <KAboutData>
#include <KIconTheme>
#include <KLocalizedQmlContext>
#include <KLocalizedString>

#include <QApplication>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQuickStyle>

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

    QQmlApplicationEngine engine;
    KLocalization::setupLocalizedContext(&engine);
    engine.loadFromModule("local.arae.araeplay.app", "Main");
    if (engine.rootObjects().isEmpty()) {
        return -1;
    }
    return app.exec();
}
