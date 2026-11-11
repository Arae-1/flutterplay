// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/offlineerrortext.h"

#include <KLocalizedString>

#include <QTest>

using namespace Araeplay;

class TestOfflineErrorText : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void noErrorGivesNoText()
    {
        QVERIFY(offlineErrorText(OfflineError()).isEmpty());
    }

    void everyCodeGivesAText()
    {
        using Code = OfflineError::Code;
        for (const Code code : {Code::Unknown, Code::DiskFull, Code::WriteError, Code::HttpError, Code::ServerError, Code::RefusedBody, Code::TooSmall,
                                Code::Network, Code::Truncated, Code::Cancelled, Code::NotInLibrary, Code::Database}) {
            QVERIFY2(!offlineErrorText(OfflineError(code)).isEmpty(), qPrintable(OfflineError(code).key()));
        }
    }

    void everyPinErrorGivesATextExceptNoneAndBusy()
    {
        QVERIFY(offlinePinErrorText(PinError::None).isEmpty());
        QVERIFY(offlinePinErrorText(PinError::Busy).isEmpty());
        for (const PinError error : {PinError::NoServer, PinError::Unreachable, PinError::NotFound, PinError::ServerError, PinError::Database}) {
            QVERIFY2(!offlinePinErrorText(error).isEmpty(), qPrintable(QString::number(static_cast<int>(error))));
        }
    }

    void everyMoveErrorGivesATextExceptNone()
    {
        QVERIFY(offlineMoveErrorText(StorageMoveError::None).isEmpty());
        for (const StorageMoveError error : {StorageMoveError::NotAbsolute, StorageMoveError::SameFolder, StorageMoveError::Nested, StorageMoveError::NotUsable,
                                             StorageMoveError::CopyFailed, StorageMoveError::OldNotRemoved}) {
            QVERIFY2(!offlineMoveErrorText(error).isEmpty(), qPrintable(QString::number(static_cast<int>(error))));
        }
    }

    void onlyTheStopReasonsThatNeedTheUserGiveATextIt()
    {
        using Reason = OfflineDownloader::StopReason;
        for (const Reason reason : {Reason::None, Reason::NoServer, Reason::Moving, Reason::NotAllowed, Reason::UserPaused}) {
            QVERIFY2(offlineStopReasonText(reason).isEmpty(), qPrintable(QString::number(static_cast<int>(reason))));
        }
        for (const Reason reason : {Reason::NoStorage, Reason::DiskFull, Reason::WriteError}) {
            QVERIFY2(!offlineStopReasonText(reason).isEmpty(), qPrintable(QString::number(static_cast<int>(reason))));
        }
    }

    void theHttpTextHasTheStatus()
    {
        QVERIFY(offlineErrorText(OfflineError(OfflineError::Code::HttpError, 503)).contains(QStringLiteral("503")));
    }

    void anOldEnglishTextReadsAsUnknown()
    {
        const OfflineError error = OfflineError::fromKey(QStringLiteral("The server answered with the HTTP status 500."));
        QCOMPARE(error.code(), OfflineError::Code::Unknown);
        QVERIFY(!offlineErrorText(error).isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestOfflineErrorText)
#include "tst_offlineerrortext.moc"
