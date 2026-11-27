// SPDX-License-Identifier: GPL-3.0-or-later
// The port of the view-level cases of src/core/queue/autotests/tst_playqueuemodel.cpp to the Rust view PlayQueueModel (crate flutterplay_desktop,
// module play_queue_model). The logic of the queue (the order, the shuffle, the filter) is in the crate flutterplay-queue, where the cases
// with the same names are. The cases here check what the view shows: the Qt signals, the roles, the model rules, and the invokables.
//
// The view takes the updates of the core. The test sends them with the feed hooks of testing.rs (play_queue_feed_*), in the order that the
// core would send them. The hooks run on this thread, so two updates sent one after the other reach the view as one delta.
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/playback_modes.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <QAbstractItemModelTester>
#include <QCoreApplication>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTest>

#include <string>

using namespace Flutterplay;

namespace
{
using ShuffleStyle = Rust::PlaybackModes::PlaybackModesShuffleStyle;

/// Let the Qt thread of the view run the updates that the hooks queued.
void flush()
{
    QCoreApplication::processEvents();
}

/// The count, the current row, and the shuffle switch, read as QML reads them.
int countOf(Rust::PlayQueueModel &queue)
{
    return queue.property("count").toInt();
}

int currentRowOf(Rust::PlayQueueModel &queue)
{
    return queue.property("currentIndex").toInt();
}

bool shuffleOf(Rust::PlayQueueModel &queue)
{
    return queue.property("shuffle").toBool();
}

/// The song ids of the rows, in order.
QStringList idsOf(Rust::PlayQueueModel &queue)
{
    const int role = queue.roleNames().key(QByteArray("id"));
    QStringList ids;
    for (int row = 0; row < countOf(queue); ++row) {
        ids.append(queue.data(queue.index(row, 0), role).toString());
    }
    return ids;
}

QString currentId(Rust::PlayQueueModel &queue)
{
    return queue.item(currentRowOf(queue)).value<Song>().id;
}

/// The ids of a text, one letter each: "abc" gives the ids a, b, and c.
QStringList letters(const QString &text)
{
    QStringList ids;
    for (const QChar letter : text) {
        ids.append(QString(letter));
    }
    return ids;
}

/// The ids of a text for the feed hooks: "abc" gives "a,b,c".
QByteArray spec(const QString &ids)
{
    QStringList parts;
    for (const QChar letter : ids) {
        parts.append(QString(letter));
    }
    return parts.join(QLatin1Char(',')).toUtf8();
}

/// The same ids as "0,1,2,...,n-1".
QByteArray numbers(int count)
{
    QStringList parts;
    for (int i = 0; i < count; ++i) {
        parts.append(QString::number(i));
    }
    return parts.join(QLatin1Char(',')).toUtf8();
}

void replaceSongs(const QByteArray &ids, int current)
{
    Flutterplay::Testing::play_queue_feed_reset(::rust::Str(ids.constData(), ids.size()));
    Flutterplay::Testing::play_queue_feed_player(current, false, 0);
    flush();
}

void playerAt(int index, bool shuffle = false)
{
    Flutterplay::Testing::play_queue_feed_player(index, shuffle, 0);
    flush();
}

void moveRows(int from, int to, int count = 1)
{
    Flutterplay::Testing::play_queue_feed_move(from, to, count);
    flush();
}

} // namespace

class TestPlayQueueModelRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    /// The view announces the song inside the reset: the listener sees the new rows, and the order is the one of the C++ class.
    void replaceAnnouncesTheSongBeforeTheViewsGetTheReset()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        Rust::PlaybackModes modes;
        queue.setModes(&modes);
        replaceSongs(spec(QStringLiteral("x")), 0);

        QStringList events;
        QStringList idsAtAnnouncement;
        connect(&queue, &QAbstractItemModel::modelAboutToBeReset, this, [&]() { events << QStringLiteral("about to reset"); });
        connect(&queue, &Rust::PlayQueueModel::currentSongChanged, this, [&]() {
            events << QStringLiteral("song");
            idsAtAnnouncement = idsOf(queue);
        });
        connect(&queue, &QAbstractItemModel::modelReset, this, [&]() { events << QStringLiteral("reset"); });
        connect(&queue, &Rust::PlayQueueModel::contentChanged, this, [&]() { events << QStringLiteral("content"); });

        Flutterplay::Testing::play_queue_feed_reset(::rust::Str("a,b,c"));
        Flutterplay::Testing::play_queue_feed_player(1, false, 0);
        flush();

        // The player starts the audio from the signal. The views build their rows at the reset, which takes long on a slow machine.
        QCOMPARE(events, (QStringList{QStringLiteral("about to reset"), QStringLiteral("song"), QStringLiteral("reset"), QStringLiteral("content")}));
        // The listener sees the new queue already.
        QCOMPARE(idsAtAnnouncement, (QStringList{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}));
        QCOMPARE(currentId(queue), QStringLiteral("b"));
    }

    /// A replace is one reset of the model: no row is inserted or removed one by one.
    void replaceReplacesTheRowsInOneReset()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        QAbstractItemModelTester tester(&queue);
        QSignalSpy resets(&queue, SIGNAL(modelReset()));
        QSignalSpy inserts(&queue, SIGNAL(rowsInserted(QModelIndex, int, int)));
        QSignalSpy removes(&queue, SIGNAL(rowsRemoved(QModelIndex, int, int)));

        Flutterplay::Testing::play_queue_feed_reset(::rust::Str(numbers(200).constData(), numbers(200).size()));
        flush();

        QCOMPARE(resets.count(), 1);
        QCOMPARE(inserts.count(), 0);
        QCOMPARE(removes.count(), 0);
        QCOMPARE(countOf(queue), 200);
    }

    void removeOutsideQueueFails()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        QAbstractItemModelTester tester(&queue);
        replaceSongs(spec(QStringLiteral("a")), 0);
        QVERIFY(!queue.removeAt(3));
        QVERIFY(!queue.removeAt(-1));
        QCOMPARE(countOf(queue), 1);
    }

    void moveKeepsCurrentSong_data()
    {
        QTest::addColumn<int>("from");
        QTest::addColumn<int>("to");
        QTest::addColumn<int>("current");
        QTest::addColumn<QString>("expected");

        QTest::newRow("current down") << 1 << 3 << 1 << QStringLiteral("acdb");
        QTest::newRow("before to after current") << 0 << 2 << 1 << QStringLiteral("bcad");
        QTest::newRow("after to before current") << 3 << 0 << 1 << QStringLiteral("dabc");
        QTest::newRow("before to before current") << 0 << 0 << 1 << QStringLiteral("abcd");
        QTest::newRow("current up") << 2 << 0 << 2 << QStringLiteral("cabd");
    }

    /// The core sends the move and the new row of the current song. The view keeps the model valid and the current song.
    void moveKeepsCurrentSong()
    {
        QFETCH(int, from);
        QFETCH(int, to);
        QFETCH(int, current);
        QFETCH(QString, expected);

        Rust::PlayQueueModel queue;
        queue.followUpdates();
        QAbstractItemModelTester tester(&queue);
        replaceSongs(spec(QStringLiteral("abcd")), current);
        const QString before = currentId(queue);

        moveRows(from, to);
        playerAt(expected.indexOf(before));

        QCOMPARE(idsOf(queue), letters(expected));
        QCOMPARE(currentId(queue), before);
        QCOMPARE(queue.item(currentRowOf(queue)).value<Song>().id, before);
    }

    /// The moves outside the queue are refused by the view, and no command goes out.
    void moveOutsideQueueFails()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        QAbstractItemModelTester tester(&queue);
        replaceSongs(spec(QStringLiteral("ab")), 0);
        QVERIFY(!queue.move(0, 2));
        QVERIFY(!queue.move(-1, 0));
        QCOMPARE(countOf(queue), 2);
    }

    /// The queue empties with one change of the count.
    void clearEmptiesQueue()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        replaceSongs(spec(QStringLiteral("ab")), 0);
        QSignalSpy count(&queue, SIGNAL(countChanged()));

        Flutterplay::Testing::play_queue_feed_reset(::rust::Str(""));
        Flutterplay::Testing::play_queue_feed_player(-1, false, 0);
        flush();

        QCOMPARE(countOf(queue), 0);
        QCOMPARE(currentRowOf(queue), -1);
        QCOMPARE(count.count(), 1);
    }

    /// The roles give the fields of a song and the flag of the current row. The old row and the new row change.
    void rolesGiveSongFieldsAndCurrentFlag()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        QAbstractItemModelTester tester(&queue);
        replaceSongs(spec(QStringLiteral("ab")), 1);
        const QHash<int, QByteArray> names = queue.roleNames();
        const int title = names.key("title");
        const int isCurrent = names.key("isCurrent");
        QVERIFY(title != 0);
        QVERIFY(isCurrent != 0);
        QCOMPARE(queue.data(queue.index(0), title).toString(), QStringLiteral("Title a"));
        QCOMPARE(queue.data(queue.index(0), isCurrent).toBool(), false);
        QCOMPARE(queue.data(queue.index(1), isCurrent).toBool(), true);

        QSignalSpy changed(&queue, SIGNAL(dataChanged(QModelIndex, QModelIndex, QList<int>)));
        playerAt(0);
        QCOMPARE(changed.count(), 2);
        QCOMPARE(queue.data(queue.index(0), isCurrent).toBool(), true);
        QCOMPARE(queue.data(queue.index(1), isCurrent).toBool(), false);
    }

    /// The shuffle does not change the rows. The order of the walk is in the crate flutterplay-queue (shuffle_keeps_rows_and_plays_every_song_once).
    void shuffleKeepsRowsAndPlaysEverySongOnce()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        QAbstractItemModelTester tester(&queue);
        replaceSongs(spec(QStringLiteral("abcdef")), 2);
        playerAt(2, true);

        QCOMPARE(idsOf(queue), letters(QStringLiteral("abcdef")));
        QCOMPARE(currentId(queue), QStringLiteral("c"));
        QVERIFY(shuffleOf(queue));
    }

    /// The albums of the shuffle style are the modes of the queue. The view keeps the modes object and the rows.
    void shuffleByAlbumPlaysAlbumsInTrackOrder()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        QAbstractItemModelTester tester(&queue);
        Rust::PlaybackModes modes;
        queue.setModes(&modes);
        modes.setShuffleStyle(ShuffleStyle::ShuffleByAlbum);
        replaceSongs(spec(QStringLiteral("xyzxyz")), 0);
        playerAt(0, true);

        QCOMPARE(queue.getModes(), &modes);
        QCOMPARE(queue.getModes()->property("shuffleStyle").toInt(), static_cast<int>(PlaybackModesEnums::ShuffleByAlbum));
        QCOMPARE(idsOf(queue).size(), 6);
        QCOMPARE(currentId(queue), QStringLiteral("x"));
    }

    /// A change of the style keeps the current song. The new order is in the crate flutterplay-queue (change_of_shuffle_style...).
    void changeOfShuffleStyleBuildsANewOrderAndKeepsTheCurrentSong()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        QAbstractItemModelTester tester(&queue);
        Rust::PlaybackModes modes;
        queue.setModes(&modes);
        Flutterplay::Testing::play_queue_feed_reset(::rust::Str(numbers(12).constData(), numbers(12).size()));
        playerAt(5);
        playerAt(5, true);
        QSignalSpy currentSong(&queue, SIGNAL(currentSongChanged()));
        QSignalSpy rows(&queue, SIGNAL(rowsMoved(QModelIndex, int, int, QModelIndex, int)));

        modes.setShuffleStyle(ShuffleStyle::ShuffleByAlbum);

        QCOMPARE(currentId(queue), QStringLiteral("5"));
        QCOMPARE(currentSong.count(), 0);
        QCOMPARE(rows.count(), 0);
        QCOMPARE(countOf(queue), 12);
    }

    /// With the shuffle off, the style does not change the rows.
    void styleDoesNotChangeTheRowsWithShuffleOff()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        QAbstractItemModelTester tester(&queue);
        Rust::PlaybackModes modes;
        queue.setModes(&modes);
        replaceSongs(spec(QStringLiteral("abcd")), 0);
        QSignalSpy rows(&queue, SIGNAL(rowsMoved(QModelIndex, int, int, QModelIndex, int)));
        QSignalSpy reset(&queue, SIGNAL(modelReset()));

        modes.setShuffleStyle(ShuffleStyle::ShuffleByAlbum);

        QCOMPARE(idsOf(queue), letters(QStringLiteral("abcd")));
        QCOMPARE(rows.count(), 0);
        QCOMPARE(reset.count(), 0);
    }

    /// A change of an entry changes the data of its rows, and only the current row gives the signal for the current song.
    void updateSongChangesEveryEntryOfTheSongAndKeepsTheCurrentSong()
    {
        Rust::PlayQueueModel queue;
        queue.followUpdates();
        QAbstractItemModelTester tester(&queue);
        replaceSongs(spec(QStringLiteral("abca")), 3);
        QSignalSpy currentSong(&queue, SIGNAL(currentSongChanged()));
        QSignalSpy currentData(&queue, SIGNAL(currentSongDataChanged()));
        QSignalSpy changed(&queue, SIGNAL(dataChanged(QModelIndex, QModelIndex, QList<int>)));

        // The core sends one change for each entry of the song "a": rows 0 and 3.
        Flutterplay::Testing::play_queue_feed_change(0, 4, "");
        Flutterplay::Testing::play_queue_feed_change(3, 4, "");
        flush();

        QCOMPARE(queue.item(0).value<Song>().rating, 4);
        QCOMPARE(queue.item(3).value<Song>().rating, 4);
        QCOMPARE(queue.item(1).value<Song>().rating, 0);
        QCOMPARE(changed.size(), 2);
        QCOMPARE(currentData.size(), 1);
        QCOMPARE(currentSong.size(), 0);
        QCOMPARE(currentRowOf(queue), 3);
        QCOMPARE(idsOf(queue), letters(QStringLiteral("abca")));

        // Another song than the current song: no signal about the current song.
        Flutterplay::Testing::play_queue_feed_change(1, 0, "x");
        flush();
        QVERIFY(queue.item(1).value<Song>().isStarred());
        QCOMPARE(currentData.size(), 1);
    }

    /// The contract of the view stays the contract of the C++ class (PlayQueueModel.json), with the roles of the rows.
    void theContractOfPlayQueueModelStaysTheSame()
    {
        Rust::PlayQueueModel queue;
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/PlayQueueModel.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "PlayQueueModel.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QJsonObject actual = Testing::dumpContract(Rust::PlayQueueModel::staticMetaObject, &PlayQueueModelEnums::staticMetaObject);
        actual.insert(QStringLiteral("roles"), Testing::dumpRoles(queue));
        const QByteArray actualText = QJsonDocument(actual).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }

    /// Next and previous in shuffle mode move currentIndex and controller currentSong at once, respecting RepeatMode and playability.
    void nextAndPreviousInShuffleModeUpdateImmediately()
    {
        Rust::Playback playback;
        Rust::PlayQueueModel &queue = *playback.getQueue();
        Rust::PlaybackController &controller = *playback.getController();
        controller.recordCommands();
        QAbstractItemModelTester tester(&queue);

        Flutterplay::Testing::play_queue_feed_reset(::rust::Str("a,b,c,d"));
        Flutterplay::Testing::play_queue_feed_player(2, true, 0);
        // Shuffle order: row 2 ("c") -> row 0 ("a") -> row 3 ("d", unplayable) -> row 1 ("b").
        Flutterplay::Testing::play_queue_feed_play_order(::rust::Str("2,0,!3,1"));
        flush();

        QCOMPARE(currentRowOf(queue), 2);
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("c"));

        // Rapid Next twice without flushing core replies: skips unplayable row 3 ("d").
        controller.next();
        QCOMPARE(currentRowOf(queue), 0);
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("a"));

        controller.next();
        QCOMPARE(currentRowOf(queue), 1);
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("b"));

        // At end with RepeatOff, Next stays at row 1.
        controller.next();
        QCOMPARE(currentRowOf(queue), 1);
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("b"));

        // Previous rewinds back over unplayable row 3 to row 0 ("a").
        controller.previous();
        QCOMPARE(currentRowOf(queue), 0);
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("a"));

        // Enable RepeatAll optimistically: Previous from row 2 wraps to row 1 ("b").
        controller.previous();
        QCOMPARE(currentRowOf(queue), 2);
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("c"));

        controller.setRepeat(Rust::PlaybackController::PlaybackControllerRepeatMode::RepeatAll);
        controller.previous();
        QCOMPARE(currentRowOf(queue), 1);
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("b"));
    }
};

QTEST_GUILESS_MAIN(TestPlayQueueModelRs)
#include "tst_playqueuemodel.moc"
