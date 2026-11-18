// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/discord/discordprotocol.h"

#include <QJsonDocument>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::DiscordIpc;

class TestDiscordProtocol : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void frameHasLittleEndianHeader()
    {
        const QByteArray bytes = encodeFrame(Op::Frame, QByteArray("abc"));
        QCOMPARE(bytes.left(8), QByteArray::fromHex("0100000003000000"));
        QCOMPARE(bytes.mid(8), QByteArray("abc"));
    }

    void handshakeFrameHasVersionOneAndTheId()
    {
        const QByteArray payload = handshakePayload(QStringLiteral("700000000000000001"));
        const QJsonObject object = QJsonDocument::fromJson(payload).object();
        QCOMPARE(object.value(QLatin1String("v")).toInt(), 1);
        QCOMPARE(object.value(QLatin1String("client_id")).toString(), QStringLiteral("700000000000000001"));
        const QByteArray bytes = encodeFrame(Op::Handshake, payload);
        QCOMPARE(bytes.left(4), QByteArray::fromHex("00000000"));
        QCOMPARE(static_cast<quint8>(bytes.at(4)), static_cast<quint8>(payload.size()));
    }

    void decodesWhatTheEncoderMakes()
    {
        FrameDecoder decoder;
        decoder.feed(encodeFrame(Op::Ping, QByteArray("x")));
        const auto frame = decoder.next();
        QVERIFY(frame);
        QCOMPARE(frame->op, Op::Ping);
        QCOMPARE(frame->payload, QByteArray("x"));
        QVERIFY(!decoder.next());
        QVERIFY(!decoder.failed());
    }

    void emptyPayloadIsAFrame()
    {
        FrameDecoder decoder;
        decoder.feed(encodeFrame(Op::Pong, QByteArray()));
        const auto frame = decoder.next();
        QVERIFY(frame);
        QCOMPARE(frame->op, Op::Pong);
        QVERIFY(frame->payload.isEmpty());
    }

    void frameInSingleBytes()
    {
        const QByteArray bytes = encodeFrame(Op::Frame, QByteArray("{\"evt\":\"READY\"}"));
        FrameDecoder decoder;
        for (int i = 0; i < bytes.size() - 1; ++i) {
            decoder.feed(bytes.mid(i, 1));
            QVERIFY(!decoder.next());
        }
        decoder.feed(bytes.right(1));
        const auto frame = decoder.next();
        QVERIFY(frame);
        QCOMPARE(frame->payload, QByteArray("{\"evt\":\"READY\"}"));
    }

    void twoFramesInOnePiece()
    {
        FrameDecoder decoder;
        const QByteArray third = encodeFrame(Op::Frame, QByteArray("three"));
        decoder.feed(encodeFrame(Op::Frame, QByteArray("one")) + encodeFrame(Op::Close, QByteArray("two")) + third.left(10));
        QCOMPARE(decoder.next()->payload, QByteArray("one"));
        const auto second = decoder.next();
        QCOMPARE(second->op, Op::Close);
        QCOMPARE(second->payload, QByteArray("two"));
        QVERIFY(!decoder.next()); // The third frame is not complete: the header is here, but not the whole payload.
        QVERIFY(!decoder.failed());
        decoder.feed(third.mid(10));
        QCOMPARE(decoder.next()->payload, QByteArray("three"));
    }

    void unknownOperationIsABadFrame()
    {
        FrameDecoder decoder;
        decoder.feed(QByteArray::fromHex("0900000000000000"));
        QVERIFY(!decoder.next());
        QVERIFY(decoder.failed());
        // After a bad frame the decoder stays failed, even when good frames follow.
        decoder.feed(encodeFrame(Op::Frame, QByteArray("ok")));
        QVERIFY(!decoder.next());
        QVERIFY(decoder.failed());
    }

    void tooLargeLengthIsABadFrame()
    {
        FrameDecoder decoder;
        decoder.feed(QByteArray::fromHex("01000000ffffffff"));
        QVERIFY(!decoder.next());
        QVERIFY(decoder.failed());
    }

    void largestAllowedPayloadIsAccepted()
    {
        FrameDecoder decoder;
        decoder.feed(encodeFrame(Op::Frame, QByteArray(kMaxPayloadSize, 'a')));
        const auto frame = decoder.next();
        QVERIFY(frame);
        QCOMPARE(frame->payload.size(), static_cast<int>(kMaxPayloadSize));
    }

    void setActivityPayloadHasPidActivityAndNonce()
    {
        const QJsonObject activity{{QStringLiteral("type"), 2}, {QStringLiteral("details"), QStringLiteral("Song")}};
        const QJsonObject command = QJsonDocument::fromJson(setActivityPayload(4242, activity, QStringLiteral("n-1"))).object();
        QCOMPARE(command.value(QLatin1String("cmd")).toString(), QStringLiteral("SET_ACTIVITY"));
        QCOMPARE(command.value(QLatin1String("nonce")).toString(), QStringLiteral("n-1"));
        const QJsonObject args = command.value(QLatin1String("args")).toObject();
        QCOMPARE(args.value(QLatin1String("pid")).toInteger(), 4242);
        QCOMPARE(args.value(QLatin1String("activity")).toObject(), activity);
    }

    void clearCommandHasNullActivity()
    {
        const QJsonObject command = QJsonDocument::fromJson(setActivityPayload(7, std::nullopt, QStringLiteral("n"))).object();
        const QJsonObject args = command.value(QLatin1String("args")).toObject();
        QVERIFY(args.contains(QLatin1String("activity")));
        QVERIFY(args.value(QLatin1String("activity")).isNull());
    }

    void readsReadyEvent()
    {
        const auto message = parseMessage(QByteArray(R"({"cmd":"DISPATCH","data":{"v":1,"config":{}},"evt":"READY"})"));
        QVERIFY(message);
        QVERIFY(message->isReady());
        QVERIFY(!message->isError());
    }

    void readsErrorEvent()
    {
        const auto message = parseMessage(QByteArray(R"({"cmd":"SET_ACTIVITY","data":{"code":4000,"message":"bad"},"evt":"ERROR","nonce":"n"})"));
        QVERIFY(message);
        QVERIFY(message->isError());
        QCOMPARE(message->errorCode, 4000);
        QCOMPARE(message->errorMessage, QStringLiteral("bad"));
        QCOMPARE(message->nonce, QStringLiteral("n"));
    }

    void readsClosePayload()
    {
        const auto message = parseMessage(QByteArray(R"({"code":4000,"message":"Invalid Client ID"})"));
        QVERIFY(message);
        QCOMPARE(message->errorCode, kInvalidClientId);
    }

    void textThatIsNoObjectGivesNothing()
    {
        QVERIFY(!parseMessage(QByteArray("not json")));
        QVERIFY(!parseMessage(QByteArray("[1,2]")));
        QVERIFY(!parseMessage(QByteArray()));
    }
};

QTEST_APPLESS_MAIN(TestDiscordProtocol)
#include "tst_discordprotocol.moc"
