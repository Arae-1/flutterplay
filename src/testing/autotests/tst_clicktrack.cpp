// SPDX-License-Identifier: GPL-3.0-or-later
#include "testing/clicktrack.h"

#include <QFile>
#include <QTemporaryDir>
#include <QTest>
#include <QtEndian>

class TestClickTrack : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void headerAndSize()
    {
        QTemporaryDir dir;
        const QString path = dir.filePath(QStringLiteral("clicks.wav"));
        QVERIFY(Flutterplay::writeClickTrack(path, 3));

        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        const QByteArray data = file.readAll();
        QCOMPARE(data.size(), 44 + 3 * 8000 * 2);
        QCOMPARE(data.left(4), QByteArray("RIFF"));
        QCOMPARE(data.mid(8, 8), QByteArray("WAVEfmt "));
        QCOMPARE(data.mid(36, 4), QByteArray("data"));
        QCOMPARE(qFromLittleEndian<quint32>(data.constData() + 40), quint32(3 * 8000 * 2));
        QCOMPARE(qFromLittleEndian<quint32>(data.constData() + 24), quint32(8000));
    }

    void clicksStartEachSecond()
    {
        QTemporaryDir dir;
        const QString path = dir.filePath(QStringLiteral("clicks.wav"));
        QVERIFY(Flutterplay::writeClickTrack(path, 2));

        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        const QByteArray data = file.readAll();
        const auto sample = [&data](int index) { return qFromLittleEndian<qint16>(data.constData() + 44 + 2 * index); };
        QCOMPARE(sample(0), qint16(20000));
        QCOMPARE(sample(39), qint16(20000));
        QCOMPARE(sample(40), qint16(0));
        QCOMPARE(sample(7999), qint16(0));
        QCOMPARE(sample(8000), qint16(20000));
        QCOMPARE(sample(8040), qint16(0));
    }

    void rejectsEmptyLength()
    {
        QTemporaryDir dir;
        QString error;
        QVERIFY(!Flutterplay::writeClickTrack(dir.filePath(QStringLiteral("x.wav")), 0, &error));
        QVERIFY(!error.isEmpty());
    }

    void reportsUnwritablePath()
    {
        QString error;
        QVERIFY(!Flutterplay::writeClickTrack(QStringLiteral("/nonexistent-directory/x.wav"), 1, &error));
        QVERIFY(!error.isEmpty());
    }
};

QTEST_APPLESS_MAIN(TestClickTrack)
#include "tst_clicktrack.moc"
