// SPDX-License-Identifier: GPL-3.0-or-later
// Test vectors from draft-irtf-cfrg-cpace-21, Appendix A and Appendix B.3 (ristretto255, SHA-512).
#include "group/cpace.h"
#include "groupcryptotesting.h"

#include <QTest>

#include <sodium.h>

using namespace Araeplay;

namespace
{
QByteArray hex(const char *text)
{
    return QByteArray::fromHex(text);
}

QByteArray range(int count)
{
    QByteArray data;
    for (int i = 0; i < count; ++i) {
        data.append(static_cast<char>(i));
    }
    return data;
}

// Appendix B.3.1 to B.3.5.
const QByteArray prs = "Password";
const QByteArray ci = hex("0b415f696e69746961746f720b425f726573706f6e646572");
const QByteArray sid = hex("7e4b4791d6a8ef019b936c79fb7f2c57");
const QByteArray ada = "ADa";
const QByteArray adb = "ADb";
const QByteArray ya = hex("da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08");
const QByteArray yb = hex("d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d");
const QByteArray generator = hex("222b6b195fe84b1652badb6f6a3ae3d24341e7306967f0b8115b40d5698c7e56");
const QByteArray messageA = hex("d6bac480f2c386c394efc7c47adb9925dcd2630b64f240c50f8d0eec482b9157");
const QByteArray messageB = hex("3ea7e0b19560d7c0b0f5734f63b955286dfa8232b5ebe63324e2d9e7433f7258");
const QByteArray secretPoint = hex("80b69a8a76457ab6a4d7f887a4bf6b55a2f80ac19c333f917a05fc9887c8b40f");
} // namespace

class TestCpace : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void prependLen_data()
    {
        QTest::addColumn<QByteArray>("input");
        QTest::addColumn<QByteArray>("expected");

        QTest::newRow("empty") << QByteArray() << hex("00");
        QTest::newRow("1234") << QByteArray("1234") << hex("0431323334");
        QTest::newRow("127 bytes") << range(127) << hex("7f") + range(127);
        QTest::newRow("128 bytes") << range(128) << hex("8001") + range(128);
    }

    void prependLen()
    {
        QFETCH(QByteArray, input);
        QFETCH(QByteArray, expected);
        QCOMPARE(Cpace::prependLen(input), expected);
    }

    void lvCat()
    {
        QCOMPARE(Cpace::lvCat({"1234", "5", "", "678"}), hex("043132333401350003363738"));
    }

    void transcriptIr()
    {
        QCOMPARE(Cpace::transcriptIr("123", "PartyA", "234", "PartyB"), hex("03313233065061727479410332333406506172747942"));
        QCOMPARE(Cpace::transcriptIr("3456", "PartyA", "2345", "PartyB"), hex("043334353606506172747941043233343506506172747942"));
    }

    void generatorStringVector()
    {
        const QByteArray expected = hex(
            "11435061636552697374726574746f3235350850617373776f726464"
            "00000000000000000000000000000000000000000000000000000000"
            "00000000000000000000000000000000000000000000000000000000"
            "00000000000000000000000000000000000000000000000000000000"
            "00000000000000000000000000000000180b415f696e69746961746f"
            "720b425f726573706f6e646572107e4b4791d6a8ef019b936c79fb7f"
            "2c57");
        QCOMPARE(expected.size(), 170);
        QCOMPARE(Cpace::generatorString("CPaceRistretto255", prs, ci, sid, Cpace::hashBlockSize), expected);
    }

    void generatorHashVector()
    {
        const QByteArray input = Cpace::generatorString("CPaceRistretto255", prs, ci, sid, Cpace::hashBlockSize);
        QByteArray hash(crypto_hash_sha512_BYTES, Qt::Uninitialized);
        crypto_hash_sha512(reinterpret_cast<unsigned char *>(hash.data()), reinterpret_cast<const unsigned char *>(input.constData()), input.size());
        QCOMPARE(hash,
                 hex("da6d3ddc8802fca9058755ffd3ebde08a9c2c74945901a258482a288"
                     "b6663af06bf645c93cd1c51512307199c80e84908916d983b34af772"
                     "05f90851a657ee27"));
    }

    // This test proves that crypto_core_ristretto255_from_hash is the element derivation of the draft.
    void generatorVector()
    {
        QCOMPARE(Cpace::calculateGenerator(prs, ci, sid), generator);
    }

    void messageVectors()
    {
        QCOMPARE(Cpace::scalarMultVfy(ya, generator), messageA);
        QCOMPARE(Cpace::scalarMultVfy(yb, generator), messageB);
    }

    void secretPointVectors()
    {
        QCOMPARE(Cpace::scalarMultVfy(ya, messageB), secretPoint);
        QCOMPARE(Cpace::scalarMultVfy(yb, messageA), secretPoint);
    }

    void transcriptVector()
    {
        const QByteArray expected = hex(
            "20d6bac480f2c386c394efc7c47adb9925dcd2630b64f240c50f8d0e"
            "ec482b915703414461203ea7e0b19560d7c0b0f5734f63b955286dfa"
            "8232b5ebe63324e2d9e7433f725803414462");
        QCOMPARE(Cpace::transcriptIr(messageA, ada, messageB, adb), expected);
    }

    void iskInputVector()
    {
        const QByteArray expected = hex(
            "15435061636552697374726574746f3235355f49534b107e4b4791d6"
            "a8ef019b936c79fb7f2c572080b69a8a76457ab6a4d7f887a4bf6b55"
            "a2f80ac19c333f917a05fc9887c8b40f20d6bac480f2c386c394efc7"
            "c47adb9925dcd2630b64f240c50f8d0eec482b915703414461203ea7"
            "e0b19560d7c0b0f5734f63b955286dfa8232b5ebe63324e2d9e7433f"
            "725803414462");
        const QByteArray input = Cpace::lvCat({"CPaceRistretto255_ISK", sid, secretPoint}) + Cpace::transcriptIr(messageA, ada, messageB, adb);
        QCOMPARE(input.size(), 146);
        QCOMPARE(input, expected);
    }

    void iskVector()
    {
        const QByteArray isk = Cpace::intermediateSessionKey(sid, secretPoint, Cpace::transcriptIr(messageA, ada, messageB, adb));
        QCOMPARE(isk,
                 hex("b69effbf61b51d56401c0f65601abe428de8206feaaf0e32198896dc"
                     "ae7b35cd2b38950a39dfd5d4a79164614c2984f7daa460b588c1e80c"
                     "3fa2068af7900447"));
    }

    // Appendix B.3.10.
    void scalarMultValid()
    {
        const QByteArray s = hex("7cd0e075fa7955ba52c02759a6c90dbbfc10e6d40aea8d283e407d88cf538a05");
        const QByteArray x = hex("2c3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c");
        QCOMPARE(Cpace::scalarMultVfy(s, x), hex("7c13645fe790a468f62c39beb7388e541d8405d1ade69d1778c5fe3e7f6b600e"));
    }

    // Appendix B.3.11: both inputs must give no result. The protocol must abort.
    void invalidInputs()
    {
        const QByteArray s = hex("7cd0e075fa7955ba52c02759a6c90dbbfc10e6d40aea8d283e407d88cf538a05");
        const QByteArray invalid = hex("2b3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c");
        const QByteArray identity(Cpace::pointSize, '\0');

        QVERIFY(Cpace::scalarMultVfy(s, invalid).isEmpty());
        QVERIFY(Cpace::scalarMultVfy(s, identity).isEmpty());
        QVERIFY(!Cpace::isAcceptablePoint(invalid));
        QVERIFY(!Cpace::isAcceptablePoint(identity));
        QVERIFY(Cpace::isAcceptablePoint(messageA));
        QVERIFY(!Cpace::isAcceptablePoint(messageA.left(31)));
        QVERIFY(!Cpace::isAcceptablePoint(QByteArray(Cpace::pointSize, '\xff')));
    }

    void tagsAreDistinctAndRepeatable()
    {
        const QByteArray key = Cpace::macKey(sid, "isk");
        QCOMPARE(key.size(), 64);
        const QByteArray tagA = Cpace::confirmationTag(key, messageA, {});
        const QByteArray tagB = Cpace::confirmationTag(key, messageB, {});
        QCOMPARE(tagA.size(), Cpace::tagSize);
        QVERIFY(tagA != tagB);
        QCOMPARE(Cpace::confirmationTag(key, messageA, {}), tagA);
    }

    // The draft has no vector for the tag. Compare the tag with HMAC-SHA512 computed from its definition.
    void confirmationTagIsHmacSha512()
    {
        const QByteArray key(64, '\x0b');
        const QByteArray message = Cpace::lvCat({messageA, {}});
        // HMAC(K, m) = H((K ^ opad) || H((K ^ ipad) || m)) with the key padded to the 128-byte block.
        QByteArray inner(128, '\x36');
        QByteArray outer(128, '\x5c');
        for (int i = 0; i < key.size(); ++i) {
            inner[i] = static_cast<char>(inner[i] ^ key[i]);
            outer[i] = static_cast<char>(outer[i] ^ key[i]);
        }
        auto sha = [](const QByteArray &data) {
            QByteArray out(crypto_hash_sha512_BYTES, Qt::Uninitialized);
            crypto_hash_sha512(reinterpret_cast<unsigned char *>(out.data()), reinterpret_cast<const unsigned char *>(data.constData()), data.size());
            return out;
        };
        QCOMPARE(Cpace::confirmationTag(key, messageA, {}), sha(outer + sha(inner + message)));
    }

    void sessionKeysDifferPerDirectionAndSid()
    {
        const QByteArray isk(64, 'x');
        SessionKeys first;
        SessionKeys second;
        SessionKeys other;
        QVERIFY(Cpace::deriveSessionKeys(sid, isk, first));
        QVERIFY(Cpace::deriveSessionKeys(sid, isk, second));
        QVERIFY(Cpace::deriveSessionKeys(QByteArray(16, 'y'), isk, other));
        QVERIFY(first.guestToHost != first.hostToGuest);
        QVERIFY(first.guestToHost == second.guestToHost);
        QVERIFY(first.hostToGuest == second.hostToGuest);
        QVERIFY(first.guestToHost != other.guestToHost);
    }
};

QTEST_GUILESS_MAIN(TestCpace)
#include "tst_cpace.moc"
