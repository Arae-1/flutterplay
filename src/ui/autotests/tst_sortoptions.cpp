// SPDX-License-Identifier: GPL-3.0-or-later
// The proof of the QObject SortOptions as a thin shim over the Rust rules (src/ui/shim/sortoptions.h, crate flutterplay_desktop, module
// sort_options). The contract (SortOptions.json) is compared too.
#include "testing/metaobjectdump.h"
#include "ui/shim/sortoptions.h"

#include <KLocalizedString>

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTest>

using namespace Flutterplay;

class TestSortOptionsRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void fieldsAndListNamesMatchEachContext()
    {
        QCOMPARE(Rust::SortOptions::fields(QStringLiteral("albums")),
                 (QStringList{QStringLiteral("name"), QStringLiteral("artist"), QStringLiteral("year"), QStringLiteral("added"),
                              QStringLiteral("plays"), QStringLiteral("rating")}));
        QCOMPARE(Rust::SortOptions::fields(QStringLiteral("artistAlbums")),
                 (QStringList{QStringLiteral("name"), QStringLiteral("year"), QStringLiteral("added"), QStringLiteral("plays"), QStringLiteral("rating")}));
        QCOMPARE(Rust::SortOptions::fields(QStringLiteral("artists")),
                 (QStringList{QStringLiteral("name"), QStringLiteral("albums"), QStringLiteral("plays"), QStringLiteral("rating")}));
        QCOMPARE(Rust::SortOptions::fields(QStringLiteral("songs")),
                 (QStringList{QStringLiteral("title"), QStringLiteral("artist"), QStringLiteral("album"), QStringLiteral("year"),
                              QStringLiteral("duration"), QStringLiteral("added"), QStringLiteral("plays"), QStringLiteral("rating")}));
        QCOMPARE(Rust::SortOptions::fields(QStringLiteral("albumSongs")),
                 (QStringList{QStringLiteral("order"), QStringLiteral("title"), QStringLiteral("artist"), QStringLiteral("duration"),
                              QStringLiteral("plays"), QStringLiteral("rating")}));
        QCOMPARE(Rust::SortOptions::fields(QStringLiteral("playlistSongs")),
                 (QStringList{QStringLiteral("order"), QStringLiteral("title"), QStringLiteral("artist"), QStringLiteral("album"),
                              QStringLiteral("year"), QStringLiteral("duration"), QStringLiteral("added"), QStringLiteral("plays"),
                              QStringLiteral("rating")}));
        QCOMPARE(Rust::SortOptions::fields(QStringLiteral("searchSongs")),
                 (QStringList{QStringLiteral("relevance"), QStringLiteral("title"), QStringLiteral("artist"), QStringLiteral("album"),
                              QStringLiteral("year"), QStringLiteral("duration"), QStringLiteral("plays"), QStringLiteral("rating")}));
        QCOMPARE(Rust::SortOptions::fields(QStringLiteral("playlists")),
                 (QStringList{QStringLiteral("name"), QStringLiteral("songs"), QStringLiteral("duration"), QStringLiteral("changed")}));
        QCOMPARE(Rust::SortOptions::fields(QStringLiteral("history")),
                 (QStringList{QStringLiteral("time"), QStringLiteral("title"), QStringLiteral("artist"), QStringLiteral("album"),
                              QStringLiteral("year"), QStringLiteral("duration")}));
        QVERIFY(Rust::SortOptions::fields(QStringLiteral("nope")).isEmpty());
        QVERIFY(Rust::SortOptions::fields(QString()).isEmpty());

        QCOMPARE(Rust::SortOptions::listName(QStringLiteral("albums")), QStringLiteral("albums"));
        QCOMPARE(Rust::SortOptions::listName(QStringLiteral("artistAlbums")), QStringLiteral("albums"));
        QCOMPARE(Rust::SortOptions::listName(QStringLiteral("artists")), QStringLiteral("artists"));
        QCOMPARE(Rust::SortOptions::listName(QStringLiteral("songs")), QStringLiteral("songs"));
        QCOMPARE(Rust::SortOptions::listName(QStringLiteral("albumSongs")), QStringLiteral("songs"));
        QCOMPARE(Rust::SortOptions::listName(QStringLiteral("playlistSongs")), QStringLiteral("songs"));
        QCOMPARE(Rust::SortOptions::listName(QStringLiteral("searchSongs")), QStringLiteral("songs"));
        QCOMPARE(Rust::SortOptions::listName(QStringLiteral("playlists")), QStringLiteral("playlists"));
        QCOMPARE(Rust::SortOptions::listName(QStringLiteral("history")), QStringLiteral("history"));
        QCOMPARE(Rust::SortOptions::listName(QStringLiteral("nope")), QString());
        QCOMPARE(Rust::SortOptions::listName(QString()), QString());
    }

    void labelsCoverAllFieldsAndContexts()
    {
        QCOMPARE(Rust::SortOptions::label(QStringLiteral("albumSongs"), QStringLiteral("order")), QStringLiteral("Album order"));
        QCOMPARE(Rust::SortOptions::label(QStringLiteral("playlistSongs"), QStringLiteral("order")), QStringLiteral("Playlist order"));
        QCOMPARE(Rust::SortOptions::label(QStringLiteral("searchSongs"), QStringLiteral("relevance")), QStringLiteral("Best match"));
        QCOMPARE(Rust::SortOptions::label(QStringLiteral("albums"), QStringLiteral("nope")), QStringLiteral("nope"));
        QCOMPARE(Rust::SortOptions::label(QStringLiteral("albums"), QString()), QString());

        for (const QString &context : {QStringLiteral("albums"), QStringLiteral("artistAlbums"), QStringLiteral("artists"), QStringLiteral("songs"),
                                       QStringLiteral("albumSongs"), QStringLiteral("playlistSongs"), QStringLiteral("searchSongs"),
                                       QStringLiteral("playlists"), QStringLiteral("history")}) {
            for (const QString &field : Rust::SortOptions::fields(context)) {
                QVERIFY2(!Rust::SortOptions::label(context, field).isEmpty(), qPrintable(context + QLatin1Char(':') + field));
            }
        }
    }

    void effectiveAndMakeFollowContextRules()
    {
        const SortSpec made = Rust::SortOptions::make(QStringLiteral("year"), true);
        QCOMPARE(made.field, QStringLiteral("year"));
        QVERIFY(made.descending);

        QCOMPARE(Rust::SortOptions::effective(QStringLiteral("albums"), made), made);
        QCOMPARE(Rust::SortOptions::effective(QStringLiteral("artists"), made), (SortSpec{QStringLiteral("name"), false}));
        QCOMPARE(Rust::SortOptions::effective(QStringLiteral("artistAlbums"), SortSpec()), (SortSpec{QStringLiteral("year"), true}));
        QCOMPARE(Rust::SortOptions::effective(QStringLiteral("nope"), made), SortSpec());
    }

    /// The shim has the contract of the C++ class (the file of the type). The registration is in qmltypes.h and tst_qmlcontract.
    void theContractOfSortOptionsStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/SortOptions.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "SortOptions.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::SortOptions::staticMetaObject)).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestSortOptionsRs)
#include "tst_sortoptions.moc"
