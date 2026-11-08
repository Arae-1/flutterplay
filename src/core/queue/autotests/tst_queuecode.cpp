// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/queue/queuecode.h"

#include <QElapsedTimer>
#include <QRandomGenerator>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;
using Error = QueueCode::Error;

Q_DECLARE_METATYPE(Araeplay::QueueCode::Error)

namespace
{
QStringList makeIds(int count)
{
    QStringList ids;
    for (int i = 0; i < count; ++i) {
        // 22 characters, like the ids of Navidrome.
        ids.append(QStringLiteral("%1").arg(quint64(i) * 7919 + 1, 22, 36, QLatin1Char('x')));
    }
    return ids;
}

/// Make a code from a payload and a checksum, for tests of data that the encoder would not make.
QString codeOfData(const QByteArray &data, int version = 1)
{
    return QStringLiteral("araeplay-queue:%1:").arg(version) + QString::fromLatin1(data.toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals));
}

QByteArray dataOfPayload(const QByteArray &payload)
{
    QByteArray data;
    const quint32 sum = QueueCode::crc32(payload);
    for (int shift = 24; shift >= 0; shift -= 8) {
        data.append(char((sum >> shift) & 0xFF));
    }
    return data + qCompress(payload, 9);
}
} // namespace

class TestQueueCode : public QObject
{
    Q_OBJECT

    inline static QtMessageHandler s_previousHandler = nullptr;

private Q_SLOTS:
    void initTestCase()
    {
        // qUncompress() warns about corrupt data. Many tests use corrupt data on purpose.
        s_previousHandler = qInstallMessageHandler([](QtMsgType type, const QMessageLogContext &context, const QString &message) {
            if (!message.startsWith(QLatin1String("qUncompress"))) {
                s_previousHandler(type, context, message);
            }
        });
    }
    void cleanupTestCase()
    {
        qInstallMessageHandler(s_previousHandler);
    }

    void crcHasTheKnownValue()
    {
        QCOMPARE(QueueCode::crc32("123456789"), quint32(0xCBF43926));
        QCOMPARE(QueueCode::crc32(QByteArray()), quint32(0));
    }

    void roundTrip_data()
    {
        QTest::addColumn<QStringList>("ids");
        QTest::newRow("one") << QStringList{QStringLiteral("abc123")};
        QTest::newRow("five") << makeIds(5);
        QTest::newRow("5000") << makeIds(QueueCode::kMaxSongs);
        QTest::newRow("duplicates") << QStringList{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("a")};
        QTest::newRow("odd ids") << QStringList{QStringLiteral("-"), QStringLiteral("_"), QStringLiteral("0"), QStringLiteral("-_-A9z"), QString(QueueCode::kMaxIdLength, QLatin1Char('Q'))};
    }
    void roundTrip()
    {
        QFETCH(QStringList, ids);
        Error error = Error::Damaged;
        const QString code = QueueCode::encode(ids, &error);
        QCOMPARE(error, Error::None);
        QVERIFY(code.startsWith(QLatin1String("araeplay-queue:1:")));
        QVERIFY(!code.contains(QLatin1Char('=')));
        QVERIFY(!code.contains(QLatin1Char('+')));
        QVERIFY(!code.contains(QLatin1Char('/')));
        const QueueCode::Decoded decoded = QueueCode::decode(code);
        QVERIFY(decoded.ok());
        QCOMPARE(decoded.ids, ids);
    }

    void theCodeIsStable()
    {
        const QStringList ids{QStringLiteral("a"), QStringLiteral("b")};
        QCOMPARE(QueueCode::encode(ids), QueueCode::encode(ids));
        // A code that an older run made must stay readable.
        const QueueCode::Decoded decoded = QueueCode::decode(QueueCode::encode(ids));
        QCOMPARE(decoded.ids, ids);
    }

    void theCodeHoldsNothingButTheIds()
    {
        const QString code = QueueCode::encode({QStringLiteral("song-one")});
        const QByteArray data = QByteArray::fromBase64(code.section(QLatin1Char(':'), 2).toLatin1(), QByteArray::Base64UrlEncoding);
        QCOMPARE(qUncompress(data.mid(4)), QByteArray("song-one"));
    }

    void encodeRefuses_data()
    {
        QTest::addColumn<QStringList>("ids");
        QTest::addColumn<Error>("error");
        QTest::newRow("empty") << QStringList() << Error::NoSongs;
        QTest::newRow("too many") << makeIds(QueueCode::kMaxSongs + 1) << Error::TooLarge;
        QTest::newRow("empty id") << QStringList{QString()} << Error::InvalidId;
        QTest::newRow("space") << QStringList{QStringLiteral("a b")} << Error::InvalidId;
        QTest::newRow("newline") << QStringList{QStringLiteral("a\nb")} << Error::InvalidId;
        QTest::newRow("unicode") << QStringList{QStringLiteral("café")} << Error::InvalidId;
        QTest::newRow("too long") << QStringList{QString(QueueCode::kMaxIdLength + 1, QLatin1Char('a'))} << Error::InvalidId;
    }
    void encodeRefuses()
    {
        QFETCH(QStringList, ids);
        QFETCH(Error, error);
        Error actual = Error::None;
        QVERIFY(QueueCode::encode(ids, &actual).isEmpty());
        QCOMPARE(actual, error);
    }

    void safeIds_data()
    {
        QTest::addColumn<QString>("id");
        QTest::addColumn<bool>("safe");
        QTest::newRow("alnum") << QStringLiteral("Abc09") << true;
        QTest::newRow("dash underscore") << QStringLiteral("a-b_c") << true;
        QTest::newRow("slash") << QStringLiteral("a/b") << false;
        QTest::newRow("dot dot") << QStringLiteral("..") << false;
        QTest::newRow("ampersand") << QStringLiteral("a&b=c") << false;
        QTest::newRow("percent") << QStringLiteral("%2e") << false;
        QTest::newRow("question") << QStringLiteral("a?b") << false;
        QTest::newRow("nul") << QString(QChar(0)) << false;
        QTest::newRow("empty") << QString() << false;
    }
    void safeIds()
    {
        QFETCH(QString, id);
        QFETCH(bool, safe);
        QCOMPARE(QueueCode::isSafeId(id), safe);
    }

    void decodeAcceptsDamageFromChats_data()
    {
        QTest::addColumn<QString>("prefix");
        QTest::addColumn<QString>("suffix");
        QTest::addColumn<int>("breakEvery");
        QTest::newRow("plain") << QString() << QString() << 0;
        QTest::newRow("spaces") << QStringLiteral("  \n\t") << QStringLiteral(" \r\n ") << 0;
        QTest::newRow("quotes") << QStringLiteral("\"") << QStringLiteral("\"") << 0;
        QTest::newRow("curly quotes") << QStringLiteral("“") << QStringLiteral("”") << 0;
        QTest::newRow("single quotes") << QStringLiteral("'") << QStringLiteral("'") << 0;
        QTest::newRow("backticks") << QStringLiteral("`") << QStringLiteral("`") << 0;
        QTest::newRow("brackets") << QStringLiteral("<") << QStringLiteral(">") << 0;
        QTest::newRow("line breaks") << QString() << QString() << 40;
        QTest::newRow("breaks and quotes") << QStringLiteral(" \"") << QStringLiteral("\" ") << 17;
    }
    void decodeAcceptsDamageFromChats()
    {
        QFETCH(QString, prefix);
        QFETCH(QString, suffix);
        QFETCH(int, breakEvery);
        const QStringList ids = makeIds(30);
        QString code = QueueCode::encode(ids);
        if (breakEvery > 0) {
            QString broken;
            for (qsizetype i = 0; i < code.size(); ++i) {
                broken.append(code.at(i));
                if ((i + 1) % breakEvery == 0) {
                    broken.append(QLatin1String("\r\n"));
                }
            }
            code = broken;
        }
        QCOMPARE(QueueCode::decode(prefix + code + suffix).ids, ids);
    }

    void notACode_data()
    {
        QTest::addColumn<QString>("text");
        QTest::newRow("empty") << QString();
        QTest::newRow("white space") << QStringLiteral("  \n ");
        QTest::newRow("words") << QStringLiteral("hello world");
        QTest::newRow("other prefix") << QStringLiteral("araeplay-join:1:abcd");
        QTest::newRow("no version") << QStringLiteral("araeplay-queue:abcd");
        QTest::newRow("version text") << QStringLiteral("araeplay-queue:x:abcd");
        QTest::newRow("version zero") << QStringLiteral("araeplay-queue:0:abcd");
        QTest::newRow("version sign") << QStringLiteral("araeplay-queue:-1:abcd");
        QTest::newRow("version long") << QStringLiteral("araeplay-queue:99999999999999999999:abcd");
    }
    void notACode()
    {
        QFETCH(QString, text);
        QCOMPARE(QueueCode::decode(text).error, Error::NotACode);
    }

    void aNewerVersionIsNamed()
    {
        const QString code = QueueCode::encode({QStringLiteral("a")});
        QString newer = code;
        newer.replace(QLatin1String("araeplay-queue:1:"), QLatin1String("araeplay-queue:2:"));
        QCOMPARE(QueueCode::decode(newer).error, Error::NewerVersion);
        // The data of a newer version is not read at all.
        QCOMPARE(QueueCode::decode(QStringLiteral("araeplay-queue:7:!!!!")).error, Error::NewerVersion);
        QCOMPARE(QueueCode::decode(QStringLiteral("araeplay-queue:999999999:")).error, Error::NewerVersion);
    }

    void theChecksumFindsDamage()
    {
        const QString code = QueueCode::encode(makeIds(20));
        const qsizetype start = code.indexOf(QLatin1Char(':'), 15) + 1;
        int detected = 0;
        for (qsizetype i = start; i < code.size(); ++i) {
            QString damaged = code;
            // Change one character to another valid character.
            damaged[i] = code.at(i) == QLatin1Char('A') ? QLatin1Char('B') : QLatin1Char('A');
            const QueueCode::Decoded decoded = QueueCode::decode(damaged);
            QVERIFY2(!decoded.ok() || decoded.ids == makeIds(20), "a damaged code gave other songs");
            if (!decoded.ok()) {
                ++detected;
                QVERIFY(decoded.error == Error::Damaged || decoded.error == Error::InvalidId);
            }
        }
        // A change of the last character (unused bits) or of the size field of qCompress() (a larger size) can be harmless.
        // These changes give the same songs, which the loop above checks.
        QVERIFY(detected >= code.size() - start - 4);
    }

    void aCutCodeIsDamaged()
    {
        const QString code = QueueCode::encode(makeIds(20));
        for (qsizetype length = 0; length < code.size(); ++length) {
            const QueueCode::Decoded decoded = QueueCode::decode(code.left(length));
            QVERIFY2(!decoded.ok(), qPrintable(QString::number(length)));
            if (length > 17) {
                QCOMPARE(decoded.error, Error::Damaged);
            }
        }
    }

    void badCharactersAreDamage()
    {
        QCOMPARE(QueueCode::decode(QStringLiteral("araeplay-queue:1:ab$cd")).error, Error::Damaged);
        QCOMPARE(QueueCode::decode(QStringLiteral("araeplay-queue:1:")).error, Error::Damaged);
        QCOMPARE(QueueCode::decode(QStringLiteral("araeplay-queue:1:ab==")).error, Error::Damaged);
    }

    void aCodeWithoutSongsIsNamed()
    {
        QCOMPARE(QueueCode::decode(codeOfData(dataOfPayload(QByteArray()))).error, Error::NoSongs);
    }

    void aCodeWithABadIdIsNamed_data()
    {
        QTest::addColumn<QByteArray>("payload");
        QTest::newRow("slash") << QByteArray("a\nb/c");
        QTest::newRow("empty line") << QByteArray("a\n\nb");
        QTest::newRow("trailing line") << QByteArray("a\nb\n");
        QTest::newRow("query") << QByteArray("a&u=admin");
        QTest::newRow("high bytes") << QByteArray("a\xff\xfe");
        QTest::newRow("long") << QByteArray(QueueCode::kMaxIdLength + 1, 'a');
    }
    void aCodeWithABadIdIsNamed()
    {
        QFETCH(QByteArray, payload);
        QCOMPARE(QueueCode::decode(codeOfData(dataOfPayload(payload))).error, Error::InvalidId);
    }

    void tooManySongsAreRefused()
    {
        QByteArray payload;
        for (int i = 0; i < QueueCode::kMaxSongs + 1; ++i) {
            payload += i ? "\na" : "a";
        }
        QCOMPARE(QueueCode::decode(codeOfData(dataOfPayload(payload))).error, Error::TooLarge);
        // Exactly the limit works.
        payload.truncate(payload.size() - 2);
        QCOMPARE(QueueCode::decode(codeOfData(dataOfPayload(payload))).ids.size(), QueueCode::kMaxSongs);
    }

    void aLargePayloadIsRefusedBeforeItIsUnpacked()
    {
        // The data says that it has 1 GiB after unpacking. The decoder must refuse it without a large allocation.
        QByteArray data(4, '\0');
        QByteArray compressed = qCompress(QByteArray("abc"), 9);
        compressed[0] = char(0x40);
        QCOMPARE(QueueCode::decode(codeOfData(data + compressed)).error, Error::Damaged);
        // A payload of 2 MiB of one letter packs to a very small code. It is refused.
        const QByteArray big(2 * 1024 * 1024, 'a');
        QElapsedTimer timer;
        timer.start();
        QCOMPARE(QueueCode::decode(codeOfData(dataOfPayload(big))).error, Error::Damaged);
        QVERIFY(timer.elapsed() < 2000);
    }

    void aLargeTextIsRefused()
    {
        QCOMPARE(QueueCode::decode(QStringLiteral("araeplay-queue:1:") + QString(3 * 1024 * 1024, QLatin1Char('A'))).error, Error::TooLarge);
        QCOMPARE(QueueCode::decode(QStringLiteral("araeplay-queue:1:") + QString(QueueCode::kMaxDataBytes * 2, QLatin1Char('A'))).error, Error::TooLarge);
        // A text of white space only is not a code. It is refused quickly.
        QCOMPARE(QueueCode::decode(QString(5 * 1024 * 1024, QLatin1Char(' '))).error, Error::TooLarge);
    }

    void randomInputNeverCrashes()
    {
        QRandomGenerator random(12345);
        QElapsedTimer timer;
        timer.start();
        const QString good = QueueCode::encode(makeIds(50));
        for (int round = 0; round < 3000; ++round) {
            QString text;
            switch (round % 4) {
            case 0: { // random bytes as text
                QByteArray bytes(random.bounded(1, 400), '\0');
                for (char &byte : bytes) {
                    byte = char(random.bounded(256));
                }
                text = QString::fromLatin1(bytes);
                break;
            }
            case 1: { // a good prefix with a random rest
                QByteArray rest(random.bounded(0, 300), '\0');
                for (char &byte : rest) {
                    byte = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"[random.bounded(64)];
                }
                text = QStringLiteral("araeplay-queue:1:") + QString::fromLatin1(rest);
                break;
            }
            case 2: // a good code with some characters changed
                text = good;
                for (int i = 0; i < 1 + random.bounded(4); ++i) {
                    text[random.bounded(int(text.size()))] = QChar(random.bounded(32, 127));
                }
                break;
            default: // a good code, cut or with a random cut out
                text = good;
                text.remove(random.bounded(int(text.size())), random.bounded(1, 40));
                break;
            }
            const QueueCode::Decoded decoded = QueueCode::decode(text);
            if (decoded.ok()) {
                QVERIFY(!decoded.ids.isEmpty());
                for (const QString &id : decoded.ids) {
                    QVERIFY(QueueCode::isSafeId(id));
                }
            }
        }
        QVERIFY(timer.elapsed() < 20000);
    }

    void randomCompressedDataNeverCrashes()
    {

        QRandomGenerator random(777);
        for (int round = 0; round < 1500; ++round) {
            QByteArray data(random.bounded(0, 200), '\0');
            for (char &byte : data) {
                byte = char(random.bounded(256));
            }
            // Often with a plausible size header.
            if (round % 2 == 0 && data.size() > 8) {
                data[4] = 0;
                data[5] = 0;
                data[6] = 0;
                data[7] = char(random.bounded(1, 100));
            }
            QVERIFY(!QueueCode::decode(codeOfData(data)).ok());
        }
    }

    void fileRoundTrip()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString path = dir.filePath(QStringLiteral("queue.araeplay-queue"));
        const QStringList ids = makeIds(200);
        const QString code = QueueCode::encode(ids);
        QVERIFY(QueueCode::writeFile(path, code));
        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        const QByteArray bytes = file.readAll();
        QCOMPARE(bytes.count('\n'), 1);
        QVERIFY(bytes.endsWith('\n'));
        QCOMPARE(QString::fromUtf8(bytes).trimmed(), code);
        QCOMPARE(QueueCode::decodeFile(path).ids, ids);
    }

    void fileProblems()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        QCOMPARE(QueueCode::decodeFile(dir.filePath(QStringLiteral("missing"))).error, Error::Unreadable);
        QCOMPARE(QueueCode::decodeFile(dir.path()).error, Error::Unreadable);
        QVERIFY(!QueueCode::writeFile(dir.filePath(QStringLiteral("no/such/dir/file")), QStringLiteral("x")));

        const auto write = [&dir](const QString &name, const QByteArray &bytes) {
            QFile file(dir.filePath(name));
            Q_ASSERT(file.open(QIODevice::WriteOnly));
            file.write(bytes);
            return dir.filePath(name);
        };
        QCOMPARE(QueueCode::decodeFile(write(QStringLiteral("text"), "not a code")).error, Error::NotACode);
        QCOMPARE(QueueCode::decodeFile(write(QStringLiteral("empty"), QByteArray())).error, Error::NotACode);
        QCOMPARE(QueueCode::decodeFile(write(QStringLiteral("large"), QByteArray(QueueCode::kMaxFileBytes + 1, 'a'))).error, Error::TooLarge);
        // Exactly the limit is read (and is not a code).
        QCOMPARE(QueueCode::decodeFile(write(QStringLiteral("limit"), QByteArray(QueueCode::kMaxFileBytes, 'a'))).error, Error::NotACode);
        // The file may have a byte order mark and Windows line breaks.
        const QString code = QueueCode::encode(makeIds(3));
        QCOMPARE(QueueCode::decodeFile(write(QStringLiteral("bom"), QByteArray("\xEF\xBB\xBF") + code.toUtf8() + "\r\n")).ids, makeIds(3));
    }

    void playlistCodeRoundTripAndNormalization()
    {
        const QStringList ids{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")};
        Error error = Error::Damaged;
        const QString code = QueueCode::encodePlaylist(QStringLiteral("  My\r\nFavourites  "), ids, &error);
        QCOMPARE(error, Error::None);
        QVERIFY(code.startsWith(QLatin1String("araeplay-playlist:1:")));

        const QueueCode::Decoded decoded = QueueCode::decode(QStringLiteral(" \n ") + code.toUpper().left(18) + code.mid(18) + QStringLiteral(" \n"));
        QVERIFY(decoded.ok());
        QCOMPARE(decoded.name, QStringLiteral("My  Favourites"));
        QCOMPARE(decoded.ids, ids);

        const QString emptyNameCode = QueueCode::encodePlaylist(QStringLiteral(" \r\n\t "), ids);
        const QueueCode::Decoded emptyNameDecoded = QueueCode::decode(emptyNameCode);
        QVERIFY(emptyNameDecoded.ok());
        QCOMPARE(emptyNameDecoded.name, QStringLiteral("Playlist"));

        const QString longName(QueueCode::kMaxNameLength + 50, QLatin1Char('Z'));
        const QueueCode::Decoded longNameDecoded = QueueCode::decode(QueueCode::encodePlaylist(longName, ids));
        QVERIFY(longNameDecoded.ok());
        QCOMPARE(longNameDecoded.name.size(), QueueCode::kMaxNameLength);
    }

    void playlistCodeRejectsBadPayloads()
    {
        const auto playlistCodeOfPayload = [](const QByteArray &payload) {
            return QStringLiteral("araeplay-playlist:1:")
                + QString::fromLatin1(dataOfPayload(payload).toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals));
        };
        QCOMPARE(QueueCode::decode(playlistCodeOfPayload(QByteArray())).error, Error::NoSongs);
        QCOMPARE(QueueCode::decode(playlistCodeOfPayload(QByteArray("OnlyName"))).error, Error::NoSongs);
        QCOMPARE(QueueCode::decode(playlistCodeOfPayload(QByteArray("\ns1"))).error, Error::Damaged);
        QCOMPARE(QueueCode::decode(playlistCodeOfPayload(QByteArray("Bad\x07Name\ns1"))).error, Error::Damaged);
        QCOMPARE(QueueCode::decode(playlistCodeOfPayload(QByteArray(QueueCode::kMaxNameLength + 1, 'A') + "\ns1")).error, Error::Damaged);
        QCOMPARE(QueueCode::decode(playlistCodeOfPayload(QByteArray("Name\nbad/id"))).error, Error::InvalidId);
    }
};

QTEST_GUILESS_MAIN(TestQueueCode)
#include "tst_queuecode.moc"
