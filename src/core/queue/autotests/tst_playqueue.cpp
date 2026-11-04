// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/queue/playqueue.h"

#include <QTest>

using namespace Araeplay;

class TestPlayQueue : public QObject
{
    Q_OBJECT

    static PlayQueue makeQueue(const QStringList &ids, qsizetype current)
    {
        PlayQueue queue;
        for (const QString &id : ids) {
            queue.append(id);
        }
        queue.setCurrentIndex(current);
        return queue;
    }

private Q_SLOTS:
    void appendSetsCurrentSong()
    {
        PlayQueue queue;
        QCOMPARE(queue.currentIndex(), -1);
        queue.append(QStringLiteral("a"));
        QCOMPARE(queue.currentId(), QStringLiteral("a"));
    }

    void insertNextGoesAfterCurrent()
    {
        PlayQueue queue = makeQueue({QStringLiteral("a"), QStringLiteral("b")}, 0);
        queue.insertNext(QStringLiteral("x"));
        QCOMPARE(queue.ids(), (QStringList{QStringLiteral("a"), QStringLiteral("x"), QStringLiteral("b")}));
        QCOMPARE(queue.currentId(), QStringLiteral("a"));
    }

    void removeBeforeCurrentKeepsCurrentSong()
    {
        PlayQueue queue = makeQueue({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}, 2);
        QVERIFY(queue.removeAt(0));
        QCOMPARE(queue.currentId(), QStringLiteral("c"));
    }

    void removeCurrentSelectsNextSong()
    {
        PlayQueue queue = makeQueue({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}, 1);
        QVERIFY(queue.removeAt(1));
        QCOMPARE(queue.currentId(), QStringLiteral("c"));
    }

    void removeLastCurrentSelectsPreviousSong()
    {
        PlayQueue queue = makeQueue({QStringLiteral("a"), QStringLiteral("b")}, 1);
        QVERIFY(queue.removeAt(1));
        QCOMPARE(queue.currentId(), QStringLiteral("a"));
    }

    void removeOnlySongClearsCurrent()
    {
        PlayQueue queue = makeQueue({QStringLiteral("a")}, 0);
        QVERIFY(queue.removeAt(0));
        QCOMPARE(queue.currentIndex(), -1);
    }

    void removeOutsideQueueFails()
    {
        PlayQueue queue = makeQueue({QStringLiteral("a")}, 0);
        QVERIFY(!queue.removeAt(3));
    }

    void moveKeepsCurrentSong_data()
    {
        QTest::addColumn<int>("from");
        QTest::addColumn<int>("to");
        QTest::addColumn<int>("current");

        QTest::newRow("move current down") << 1 << 3 << 1;
        QTest::newRow("move before to after current") << 0 << 2 << 1;
        QTest::newRow("move after to before current") << 3 << 0 << 1;
        QTest::newRow("move before to before current") << 0 << 0 << 1;
    }

    void moveKeepsCurrentSong()
    {
        QFETCH(int, from);
        QFETCH(int, to);
        QFETCH(int, current);

        const QStringList ids{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d")};
        PlayQueue queue = makeQueue(ids, current);
        const QString before = queue.currentId();
        QVERIFY(queue.move(from, to));
        if (from == current) {
            QCOMPARE(queue.currentIndex(), to);
        }
        QCOMPARE(queue.currentId(), before);
    }
};

QTEST_APPLESS_MAIN(TestPlayQueue)
#include "tst_playqueue.moc"
