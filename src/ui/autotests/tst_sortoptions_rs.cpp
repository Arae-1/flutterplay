// SPDX-License-Identifier: GPL-3.0-or-later
// The proof of the QObject SortOptions as a thin shim over the Rust rules (src/ui/shim/sortoptions.h, crate araeplay_desktop, module
// sort_options). The C++ class Araeplay::SortOptions is still linked, so each answer of the shim is compared with the answer of the C++
// class: every context, every field, and names that are not a context or a field. The contract (SortOptions.json) is compared too.
#include "core/library/sortspec.h"
#include "testing/metaobjectdump.h"
#include "ui/glue/sortoptions.h"
#include "ui/shim/sortoptions.h"

#include <KLocalizedString>

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTest>

using namespace Araeplay;

class TestSortOptionsRs : public QObject
{
    Q_OBJECT

private:
    /// The names of the contexts, and some names that are not a context.
    static QStringList contextNames()
    {
        return {QStringLiteral("albums"),   QStringLiteral("artistAlbums"), QStringLiteral("artists"),  QStringLiteral("songs"),
                QStringLiteral("albumSongs"), QStringLiteral("playlistSongs"), QStringLiteral("searchSongs"), QStringLiteral("playlists"),
                QStringLiteral("history"),  QStringLiteral("nope"),         QString()};
    }
    /// The names of the fields, and some names that are not a field.
    static QStringList fieldNames()
    {
        return {QStringLiteral("name"),  QStringLiteral("time"),    QStringLiteral("title"),    QStringLiteral("artist"),
                QStringLiteral("album"), QStringLiteral("year"),    QStringLiteral("added"),    QStringLiteral("plays"),
                QStringLiteral("rating"), QStringLiteral("albums"), QStringLiteral("songs"),    QStringLiteral("duration"),
                QStringLiteral("changed"), QStringLiteral("order"), QStringLiteral("relevance"), QStringLiteral("random"),
                QStringLiteral("nope"),  QString()};
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void fieldsAndListNamesAreTheSame()
    {
        for (const QString &context : contextNames()) {
            QCOMPARE(Rust::SortOptions::fields(context), SortOptions::fields(context));
            QCOMPARE(Rust::SortOptions::listName(context), SortOptions::listName(context));
        }
    }

    void labelsAreTheSame()
    {
        for (const QString &context : contextNames()) {
            for (const QString &field : fieldNames()) {
                QCOMPARE(Rust::SortOptions::label(context, field), SortOptions::label(context, field));
            }
        }
    }

    void effectiveAndMakeAreTheSame()
    {
        for (const QString &field : fieldNames()) {
            for (const bool descending : {false, true}) {
                const SortSpec expectedMade = SortOptions::make(field, descending);
                const SortSpec actualMade = Rust::SortOptions::make(field, descending);
                QCOMPARE(actualMade.field, expectedMade.field);
                QCOMPARE(actualMade.descending, expectedMade.descending);
                for (const QString &context : contextNames()) {
                    const SortSpec expected = SortOptions::effective(context, expectedMade);
                    const SortSpec actual = Rust::SortOptions::effective(context, expectedMade);
                    QCOMPARE(actual.field, expected.field);
                    QCOMPARE(actual.descending, expected.descending);
                }
            }
        }
    }

    /// The shim has the contract of the C++ class (the file of the type). The registration is in qmltypes.h and tst_qmlcontract.
    void theContractOfSortOptionsStaysTheSame()
    {
        QFile file(QStringLiteral(ARAEPLAY_CONTRACT_DIR "/SortOptions.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "SortOptions.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::SortOptions::staticMetaObject)).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestSortOptionsRs)
#include "tst_sortoptions_rs.moc"
