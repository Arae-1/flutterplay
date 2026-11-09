// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlineerror.h"

#include <QSet>
#include <QTest>

using namespace Araeplay;

class TestOfflineError : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void noErrorHasAnEmptyKey()
    {
        QVERIFY(OfflineError().isNone());
        QVERIFY(OfflineError().key().isEmpty());
        QVERIFY(OfflineError::fromKey(QString()).isNone());
    }

    void everyCodeGivesTheSameCodeBack()
    {
        using Code = OfflineError::Code;
        QSet<QString> keys;
        for (const Code code : {Code::Unknown, Code::DiskFull, Code::WriteError, Code::HttpError, Code::ServerError, Code::RefusedBody, Code::TooSmall,
                                Code::Network, Code::Truncated, Code::Cancelled, Code::NotInLibrary, Code::Database}) {
            const OfflineError error(code);
            QVERIFY(!error.isNone());
            QVERIFY(!error.key().isEmpty());
            QVERIFY2(!keys.contains(error.key()), "The keys are not unique.");
            keys.insert(error.key());
            QCOMPARE(OfflineError::fromKey(error.key()), error);
        }
    }

    void theKeysAreStable()
    {
        QCOMPARE(OfflineError(OfflineError::Code::DiskFull).key(), QStringLiteral("disk-full"));
        QCOMPARE(OfflineError(OfflineError::Code::WriteError).key(), QStringLiteral("write-error"));
        QCOMPARE(OfflineError(OfflineError::Code::ServerError).key(), QStringLiteral("server-error"));
        QCOMPARE(OfflineError(OfflineError::Code::RefusedBody).key(), QStringLiteral("refused-body"));
        QCOMPARE(OfflineError(OfflineError::Code::TooSmall).key(), QStringLiteral("too-small"));
        QCOMPARE(OfflineError(OfflineError::Code::Network).key(), QStringLiteral("network"));
        QCOMPARE(OfflineError(OfflineError::Code::Truncated).key(), QStringLiteral("truncated"));
        QCOMPARE(OfflineError(OfflineError::Code::Unknown).key(), QStringLiteral("unknown"));
    }

    void anHttpErrorKeepsItsStatus()
    {
        const OfflineError error(OfflineError::Code::HttpError, 503);
        QCOMPARE(error.key(), QStringLiteral("http-error:503"));
        QCOMPARE(OfflineError::fromKey(QStringLiteral("http-error:503")).status(), 503);
        QCOMPARE(OfflineError::fromKey(QStringLiteral("http-error")).status(), 0);
        QCOMPARE(OfflineError::fromKey(QStringLiteral("http-error:x")).code(), OfflineError::Code::HttpError);
        // Only the HTTP error has a status.
        QCOMPARE(OfflineError(OfflineError::Code::Network, 503).status(), 0);
    }

    void aTextThatIsNotAKeyReadsAsUnknown()
    {
        for (const QString &old : {QStringLiteral("The server answered with the HTTP status 500."), QStringLiteral("Cancelled"), QStringLiteral("x")}) {
            const OfflineError error = OfflineError::fromKey(old);
            QCOMPARE(error.code(), OfflineError::Code::Unknown);
            QCOMPARE(error.status(), 0);
        }
    }
};

QTEST_GUILESS_MAIN(TestOfflineError)
#include "tst_offlineerror.moc"
