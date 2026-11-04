// SPDX-License-Identifier: GPL-3.0-or-later
// A fake Navidrome server with a generated library. It is a tool for tests. It is not a real server.
// The user name is "ann" and the password is "correct horse". The text on the output is the base URL.

#include "testing/fakenavidrome.h"

#include <QCommandLineParser>
#include <QCoreApplication>
#include <QTextStream>

int main(int argc, char *argv[])
{
    QCoreApplication app(argc, argv);

    QCommandLineParser parser;
    parser.addHelpOption();
    parser.addOption({QStringLiteral("artists"), QStringLiteral("Number of artists."), QStringLiteral("count"), QStringLiteral("20")});
    parser.addOption({QStringLiteral("albums"), QStringLiteral("Albums for each artist."), QStringLiteral("count"), QStringLiteral("5")});
    parser.addOption({QStringLiteral("songs"), QStringLiteral("Songs for each album."), QStringLiteral("count"), QStringLiteral("10")});
    parser.addOption({QStringLiteral("no-native"), QStringLiteral("Answer 404 on the native API.")});
    parser.process(app);

    Araeplay::Testing::FakeNavidrome server(parser.value(QStringLiteral("artists")).toInt(),
                                            parser.value(QStringLiteral("albums")).toInt(),
                                            parser.value(QStringLiteral("songs")).toInt());
    server.nativeEnabled = !parser.isSet(QStringLiteral("no-native"));
    if (!server.start()) {
        QTextStream(stderr) << "Cannot listen.\n";
        return 1;
    }
    QTextStream(stdout) << server.url().toString() << Qt::endl;
    return app.exec();
}
