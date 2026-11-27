// SPDX-License-Identifier: GPL-3.0-or-later
// A fake Navidrome server with a generated library. It is a tool for tests. It is not a real server.
// The user name is "ann" and the password is "correct horse". The text on the output is the base URL.

#include "testing/clicktrack.h"
#include "testing/fakenavidrome.h"
#include "testing/silentmp3.h"

#include <QCommandLineParser>
#include <QCoreApplication>
#include <QFile>
#include <QTemporaryDir>
#include <QTextStream>

int main(int argc, char *argv[])
{
    QCoreApplication app(argc, argv);

    QCommandLineParser parser;
    parser.addHelpOption();
    parser.addOption({QStringLiteral("artists"), QStringLiteral("Number of artists."), QStringLiteral("count"), QStringLiteral("20")});
    parser.addOption({QStringLiteral("albums"), QStringLiteral("Albums for each artist."), QStringLiteral("count"), QStringLiteral("5")});
    parser.addOption({QStringLiteral("songs"), QStringLiteral("Songs for each album."), QStringLiteral("count"), QStringLiteral("10")});
    parser.addOption({QStringLiteral("song-seconds"), QStringLiteral("Length of each song in the library, in seconds."), QStringLiteral("seconds"),
                      QStringLiteral("200")});
    parser.addOption({QStringLiteral("spread-titles"), QStringLiteral("Start the song titles with letters from A to Z in blocks.")});
    parser.addOption({QStringLiteral("no-native"), QStringLiteral("Answer 404 on the native API.")});
    parser.addOption({QStringLiteral("stream-seconds"), QStringLiteral("Length of the click track that the stream endpoint serves. 0 serves no audio."),
                      QStringLiteral("seconds"), QStringLiteral("0")});
    parser.addOption({QStringLiteral("stream-unsized"),
                      QStringLiteral("Serve the stream like a server that transcodes: MP3, no Content-Length, no seek. Use with --stream-seconds.")});
    parser.addOption({QStringLiteral("stream-rate"), QStringLiteral("With --stream-unsized: bytes each second of the stream. 0 sends all at once."),
                      QStringLiteral("bytes"), QStringLiteral("0")});
    parser.process(app);

    Flutterplay::Testing::FakeNavidrome server(parser.value(QStringLiteral("artists")).toInt(),
                                            parser.value(QStringLiteral("albums")).toInt(),
                                            parser.value(QStringLiteral("songs")).toInt());
    server.controlEnabled = true;
    server.songSeconds = parser.value(QStringLiteral("song-seconds")).toInt();
    server.spreadTitles = parser.isSet(QStringLiteral("spread-titles"));
    server.nativeEnabled = !parser.isSet(QStringLiteral("no-native"));
    QTemporaryDir directory;
    const int streamSeconds = parser.value(QStringLiteral("stream-seconds")).toInt();
    if (streamSeconds > 0 && parser.isSet(QStringLiteral("stream-unsized"))) {
        server.streamData = Flutterplay::Testing::silentMp3(streamSeconds);
        server.streamUnsized = true;
        server.streamBytesPerSecond = parser.value(QStringLiteral("stream-rate")).toInt();
    } else if (streamSeconds > 0) {
        const QString path = directory.filePath(QStringLiteral("clicks.wav"));
        QFile file(path);
        if (!Flutterplay::writeClickTrack(path, streamSeconds) || !file.open(QIODevice::ReadOnly)) {
            QTextStream(stderr) << "Cannot write the click track.\n";
            return 1;
        }
        server.streamData = file.readAll();
    }
    if (!server.start()) {
        QTextStream(stderr) << "Cannot listen.\n";
        return 1;
    }
    QTextStream(stdout) << server.url().toString() << Qt::endl;
    return app.exec();
}
