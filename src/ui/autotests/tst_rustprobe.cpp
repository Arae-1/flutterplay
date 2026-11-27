// SPDX-License-Identifier: GPL-3.0-or-later
// The helpers of the Rust UI objects (crate flutterplay_desktop, module qt_support) with the real Qt: the list model that applies the
// changes of the core, the queue of one pending change, the enum names, and the maps of the songs.
// The probe objects get their data through the real pump thread and the real dispatcher. No server runs.
#include "flutterplay_desktop/src/probe.cxxqt.h"
#include "ui/shim/recordsdata.h"
#include "testing/metaobjectdump.h"
#include "ui/autotests/probe/probetypes.h"

#include <QAbstractItemModelTester>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QSignalSpy>
#include <QTest>

#include <memory>

using namespace Flutterplay;

namespace
{
QStringList titlesOf(const QAbstractItemModel &model)
{
    QStringList titles;
    const int role = model.roleNames().key("title");
    for (int row = 0; row < model.rowCount(); ++row) {
        titles << model.index(row, 0).data(role).toString();
    }
    return titles;
}

QSet<QString> propertyNames(const QMetaObject &meta)
{
    QSet<QString> names;
    for (int index = meta.propertyOffset(); index < meta.propertyCount(); ++index) {
        names.insert(QString::fromLatin1(meta.property(index).name()));
    }
    return names;
}

QSet<QString> keysOf(const QVariantMap &map)
{
    const auto keys = map.keys();
    return QSet<QString>(keys.begin(), keys.end());
}
} // namespace

class TestRustProbe : public QObject
{
    Q_OBJECT

private:
    /// Wait until the model has this many rows. The probe sends the change through the pump thread.
    static void waitForRows(ProbeRows &model, int count)
    {
        QTRY_COMPARE_WITH_TIMEOUT(model.rowCount(QModelIndex()), count, 5000);
    }

private Q_SLOTS:
    void theModelPassesTheModelTesterWhileRowsChange()
    {
        ProbeRows model;
        QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
        QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
        QSignalSpy removed(&model, &QAbstractItemModel::rowsRemoved);
        QSignalSpy moved(&model, &QAbstractItemModel::rowsMoved);
        QSignalSpy changed(&model, &QAbstractItemModel::dataChanged);
        QSignalSpy reset(&model, &QAbstractItemModel::modelReset);

        model.postInsert(0, 5);
        waitForRows(model, 5);
        QCOMPARE(inserted.count(), 1);
        QCOMPARE(inserted.last().at(1).toInt(), 0);
        QCOMPARE(inserted.last().at(2).toInt(), 4);
        const QStringList start = titlesOf(model);
        QCOMPARE(start.size(), 5);

        model.postInsert(2, 2);
        waitForRows(model, 7);
        QCOMPARE(inserted.last().at(1).toInt(), 2);
        QCOMPARE(inserted.last().at(2).toInt(), 3);
        QCOMPARE(titlesOf(model).mid(0, 2), start.mid(0, 2));
        QCOMPARE(titlesOf(model).mid(4), start.mid(2));

        const QStringList before = titlesOf(model);
        model.postRemove(1, 3);
        waitForRows(model, 4);
        QCOMPARE(removed.count(), 1);
        QCOMPARE(removed.last().at(1).toInt(), 1);
        QCOMPARE(removed.last().at(2).toInt(), 3);
        QCOMPARE(titlesOf(model), QStringList() << before.at(0) << before.mid(4));

        // A move down and a move up. "to" is the row of the first moved row after the move.
        const QStringList beforeMoves = titlesOf(model);
        model.postMove(0, 2, 1);
        QTRY_COMPARE_WITH_TIMEOUT(moved.count(), 1, 5000);
        QStringList expected = beforeMoves;
        expected.move(0, 2);
        QCOMPARE(titlesOf(model), expected);
        model.postMove(3, 1, 1);
        QTRY_COMPARE_WITH_TIMEOUT(moved.count(), 2, 5000);
        expected.move(3, 1);
        QCOMPARE(titlesOf(model), expected);
        // A block of two rows.
        model.postMove(0, 2, 2);
        QTRY_COMPARE_WITH_TIMEOUT(moved.count(), 3, 5000);
        QStringList block = expected.mid(0, 2);
        expected.erase(expected.begin(), expected.begin() + 2);
        for (int i = 0; i < block.size(); ++i) {
            expected.insert(2 + i, block.at(i));
        }
        QCOMPARE(titlesOf(model), expected);

        model.postChange(1);
        QTRY_COMPARE_WITH_TIMEOUT(changed.count(), 1, 5000);
        QCOMPARE(changed.last().at(0).value<QModelIndex>().row(), 1);
        QCOMPARE(changed.last().at(1).value<QModelIndex>().row(), 1);
        QCOMPARE(titlesOf(model).at(1), QStringLiteral("changed"));

        model.postReset(3);
        QTRY_COMPARE_WITH_TIMEOUT(reset.count(), 1, 5000);
        QCOMPARE(model.rowCount(QModelIndex()), 3);
        QCOMPARE(model.getCount(), 3);
    }

    void theCountPropertyFollowsTheRowsAndSendsItsSignal()
    {
        ProbeRows model;
        QSignalSpy countChanged(&model, &ProbeRows::countChanged);
        model.postInsert(0, 4);
        QTRY_COMPARE_WITH_TIMEOUT(model.getCount(), 4, 5000);
        QCOMPARE(countChanged.count(), 1);
        model.postChange(0);
        model.postRemove(0, 4);
        QTRY_COMPARE_WITH_TIMEOUT(model.getCount(), 0, 5000);
        QCOMPARE(countChanged.count(), 2);
    }

    void manyChangesInARowKeepTheirOrder()
    {
        ProbeRows model;
        QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
        QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
        for (int i = 0; i < 200; ++i) {
            model.postInsert(i, 1);
        }
        waitForRows(model, 200);
        QCOMPARE(inserted.count(), 200);
        // The titles hold the entry numbers, and each insert was at the end: the numbers go up.
        QStringList titles = titlesOf(model);
        QStringList sorted = titles;
        std::sort(sorted.begin(), sorted.end(), [](const QString &a, const QString &b) { return a.mid(4).toInt() < b.mid(4).toInt(); });
        QCOMPARE(titles, sorted);
    }

    void aModelThatIsGoneDoesNotHarmThePump()
    {
        for (int round = 0; round < 20; ++round) {
            auto gone = std::make_unique<ProbeRows>();
            gone->postInsert(0, 1);
            // The pump sends the change while the model dies. Qt drops the queued call, and the registration ends.
            gone.reset();
        }
        // A model that lives gets the changes that come after it, in order.
        ProbeRows keep;
        keep.postReset(2);
        waitForRows(keep, 2);
        keep.postInsert(2, 1);
        waitForRows(keep, 3);
    }

    void onlyTheLatestValueOfAFastPropertyIsKept()
    {
        ProbeAlpha alpha;
        // The thread of the test does not run the event loop while it sends. A call for each value would give 1000 applications.
        for (int value = 0; value < 1000; ++value) {
            alpha.postNotice(QStringLiteral("alpha"), value);
        }
        QTRY_COMPARE_WITH_TIMEOUT(alpha.getLevel(), 999, 5000);
        QVERIFY2(alpha.getApplied() < 100, qPrintable(QString::number(alpha.getApplied())));
        QVERIFY(alpha.getApplied() >= 1);
        QCOMPARE(int(alpha.getState()), 999 % 3);
    }

    void aNoticeForOneObjectDoesNotReachTheOther()
    {
        ProbeAlpha alpha;
        ProbeBeta beta;
        alpha.postNotice(QStringLiteral("beta"), 7);
        QTRY_COMPARE_WITH_TIMEOUT(beta.getLevel(), 7, 5000);
        QCOMPARE(alpha.getLevel(), 0);
        alpha.postNotice(QStringLiteral("alpha"), 8);
        QTRY_COMPARE_WITH_TIMEOUT(alpha.getLevel(), 8, 5000);
        QCOMPARE(beta.getLevel(), 7);
    }

    void twoObjectsWithTheSameEnumNameWorkInQml()
    {
        QQmlEngine engine;
        QQmlComponent component(&engine, QStringLiteral("local.arae.flutterplay.probe"), QStringLiteral("EnumProbe"));
        QVERIFY2(component.isReady(), qPrintable(component.errorString()));
        std::unique_ptr<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        // "State" of the two objects has other keys: Done is 2 for the first and 3 for the second.
        QCOMPARE(root->property("alphaDone").toInt(), 2);
        QCOMPARE(root->property("betaDone").toInt(), 3);
        QCOMPARE(root->property("betaFailed").toInt(), 2);
        // The access without the name of the enum, as the QML pages use it (Backend.Ready).
        QCOMPARE(root->property("alphaBusy").toInt(), 1);
        QCOMPARE(root->property("betaRunning").toInt(), 1);
        // The enum that the Rust object has itself stays visible.
        QCOMPARE(root->property("alphaOwn").toInt(), 1);

        // A property of the Rust enum type compares equal to the value of the bare name.
        auto *alpha = root->property("alpha").value<ProbeAlpha *>();
        auto *beta = root->property("beta").value<ProbeBeta *>();
        QVERIFY(alpha && beta);
        QCOMPARE(root->property("alphaIsBusy").toBool(), false);
        alpha->postNotice(QStringLiteral("alpha"), 1);
        alpha->postNotice(QStringLiteral("beta"), 2);
        QTRY_VERIFY_WITH_TIMEOUT(root->property("alphaIsBusy").toBool(), 5000);
        QTRY_VERIFY_WITH_TIMEOUT(root->property("betaIsFailed").toBool(), 5000);
    }

    void theEnumsOfTheShimsHaveTheValuesOfTheRustEnums()
    {
        // The static_asserts in probetypes.h check the keys at compile time. Here the meta objects give the same list.
        const auto keysOfEnum = [](const QMetaObject &meta, const char *name) {
            const QMetaEnum metaEnum = meta.enumerator(meta.indexOfEnumerator(name));
            QMap<QString, int> keys;
            for (int key = 0; key < metaEnum.keyCount(); ++key) {
                keys.insert(QString::fromLatin1(metaEnum.key(key)), metaEnum.value(key));
            }
            return keys;
        };
        QCOMPARE(keysOfEnum(ProbeAlpha::staticMetaObject, "ProbeAlphaState"), keysOfEnum(ProbeAlphaEnums::staticMetaObject, "State"));
        QCOMPARE(keysOfEnum(ProbeBeta::staticMetaObject, "ProbeBetaState"), keysOfEnum(ProbeBetaEnums::staticMetaObject, "State"));
    }

    void theContractToolGivesTheBareEnumName()
    {
        using namespace Flutterplay::Testing;
        const auto enumNames = [](const QJsonObject &contract) {
            QStringList names;
            for (const QJsonValue &entry : contract.value(QLatin1String("enums")).toArray()) {
                names << entry.toObject().value(QLatin1String("name")).toString();
            }
            return names;
        };
        const auto stateType = [](const QJsonObject &contract) {
            for (const QJsonValue &entry : contract.value(QLatin1String("properties")).toArray()) {
                if (entry.toObject().value(QLatin1String("name")) == QLatin1String("state")) {
                    return entry.toObject().value(QLatin1String("type")).toString();
                }
            }
            return QString();
        };
        // With the extension class, the enum of the extension is the enum that QML sees.
        const QJsonObject alpha = dumpContract(ProbeAlpha::staticMetaObject, &ProbeAlphaEnums::staticMetaObject);
        const QJsonObject beta = dumpContract(ProbeBeta::staticMetaObject, &ProbeBetaEnums::staticMetaObject);
        QCOMPARE(enumNames(alpha), QStringList{QStringLiteral("State")});
        QCOMPARE(enumNames(beta), QStringList{QStringLiteral("State")});
        QCOMPARE(stateType(alpha), QStringLiteral("State"));
        QCOMPARE(stateType(beta), QStringLiteral("State"));
        QCOMPARE(alpha.value(QLatin1String("enums")).toArray().at(0).toObject().value(QLatin1String("keys")).toObject().size(), 3);
        QCOMPARE(beta.value(QLatin1String("enums")).toArray().at(0).toObject().value(QLatin1String("keys")).toObject().size(), 4);
        // Without it, the unique name of the Rust enum gives the same bare name and the same keys.
        QCOMPARE(dumpContract(ProbeAlpha::staticMetaObject).value(QLatin1String("enums")).toArray().at(0).toObject().value(QLatin1String("name")),
                 QStringLiteral("State"));
        QCOMPARE(dumpEnums(ProbeAlpha::staticMetaObject).at(0).toObject().value(QLatin1String("keys")),
                 alpha.value(QLatin1String("enums")).toArray().at(0).toObject().value(QLatin1String("keys")));
    }

    void theMapsOfSongAlbumAndArtistHaveTheKeysOfTheCppGadgets()
    {
        ProbeRows model;
        const QSet<QString> song = keysOf(model.sampleMap(0));
        const QSet<QString> songProperties = propertyNames(Song::staticMetaObject);
        // The map has all properties of Song and the six ReplayGain members that are no properties.
        QSet<QString> expectedSong = songProperties;
        for (const char *name : {"replayGainTrackGain", "replayGainAlbumGain", "replayGainTrackPeak", "replayGainAlbumPeak", "replayGainBaseGain",
                                 "replayGainFallbackGain"}) {
            expectedSong.insert(QLatin1String(name));
        }
        QCOMPARE(song, expectedSong);
        QCOMPARE(keysOf(model.sampleMap(1)), propertyNames(Album::staticMetaObject));
        QCOMPARE(keysOf(model.sampleMap(2)), propertyNames(Artist::staticMetaObject));
    }

    void theTypesOfTheMapValuesMatchTheGadgets()
    {
        ProbeRows model;
        const QVariantMap song = model.sampleMap(0);
        const Song gadget;
        for (int index = Song::staticMetaObject.propertyOffset(); index < Song::staticMetaObject.propertyCount(); ++index) {
            const QMetaProperty property = Song::staticMetaObject.property(index);
            const QVariant value = song.value(QString::fromLatin1(property.name()));
            QCOMPARE(QMetaType(value.metaType()).id() == property.typeId() || value.canConvert(property.metaType()), true);
            QCOMPARE(value, property.readOnGadget(&gadget));
        }
    }
};

QTEST_MAIN(TestRustProbe)
#include "tst_rustprobe.moc"
