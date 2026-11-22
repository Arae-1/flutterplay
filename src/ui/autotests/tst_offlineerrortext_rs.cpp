// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_offlineerrortext.cpp. The texts come from the Rust rules (araeplay_desktop, src/offline_text.rs)
// and the shim (src/ui/shim/offlinetexts.cpp). The case names are the names of the C++ test.
#include "araeplay_desktop/src/offline_text.cxx.h"
#include "core/offline/offlinedownloader.h"
#include "core/offline/offlineerror.h"
#include "ui/shim/offlinetexts.h"

#include <KLocalizedString>

#include <QTest>

using namespace Araeplay;

namespace
{
// The numbers of the C++ enums are the numbers of the Rust enums (the rules take the numbers).
QString fileText(const OfflineError &error)
{
    const std::int32_t status = error.status();
    return Shim::offlineText(Araeplay::OfflineRules::file_error_text(static_cast<std::uint8_t>(error.code()), status), status);
}

QString pinText(PinError error)
{
    return Shim::offlineText(Araeplay::OfflineRules::pin_error_text(static_cast<std::uint8_t>(error)), 0);
}

QString moveText(StorageMoveError error)
{
    return Shim::offlineText(Araeplay::OfflineRules::move_error_text(static_cast<std::uint8_t>(error)), 0);
}

QString stopText(OfflineDownloader::StopReason reason)
{
    return Shim::offlineText(Araeplay::OfflineRules::stop_reason_text(static_cast<std::uint8_t>(reason)), 0);
}
} // namespace

class TestOfflineErrorTextRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void noErrorGivesNoText()
    {
        QVERIFY(fileText(OfflineError()).isEmpty());
    }

    void everyCodeGivesAText()
    {
        using Code = OfflineError::Code;
        for (const Code code : {Code::Unknown, Code::DiskFull, Code::WriteError, Code::HttpError, Code::ServerError, Code::RefusedBody, Code::TooSmall,
                                Code::Network, Code::Truncated, Code::Cancelled, Code::NotInLibrary, Code::Database}) {
            QVERIFY2(!fileText(OfflineError(code)).isEmpty(), qPrintable(OfflineError(code).key()));
        }
    }

    void everyPinErrorGivesATextExceptNoneAndBusy()
    {
        QVERIFY(pinText(PinError::None).isEmpty());
        QVERIFY(pinText(PinError::Busy).isEmpty());
        for (const PinError error : {PinError::NoServer, PinError::Unreachable, PinError::NotFound, PinError::ServerError, PinError::Database}) {
            QVERIFY2(!pinText(error).isEmpty(), qPrintable(QString::number(static_cast<int>(error))));
        }
    }

    void everyMoveErrorGivesATextExceptNone()
    {
        QVERIFY(moveText(StorageMoveError::None).isEmpty());
        for (const StorageMoveError error : {StorageMoveError::NotAbsolute, StorageMoveError::SameFolder, StorageMoveError::Nested, StorageMoveError::NotUsable,
                                             StorageMoveError::CopyFailed, StorageMoveError::OldNotRemoved}) {
            QVERIFY2(!moveText(error).isEmpty(), qPrintable(QString::number(static_cast<int>(error))));
        }
    }

    void onlyTheStopReasonsThatNeedTheUserGiveATextIt()
    {
        using Reason = OfflineDownloader::StopReason;
        for (const Reason reason : {Reason::None, Reason::NoServer, Reason::Moving, Reason::NotAllowed, Reason::UserPaused}) {
            QVERIFY2(stopText(reason).isEmpty(), qPrintable(QString::number(static_cast<int>(reason))));
        }
        for (const Reason reason : {Reason::NoStorage, Reason::DiskFull, Reason::WriteError}) {
            QVERIFY2(!stopText(reason).isEmpty(), qPrintable(QString::number(static_cast<int>(reason))));
        }
    }

    void theHttpTextHasTheStatus()
    {
        QVERIFY(fileText(OfflineError(OfflineError::Code::HttpError, 503)).contains(QStringLiteral("503")));
    }

    void anOldEnglishTextReadsAsUnknown()
    {
        const OfflineError error = OfflineError::fromKey(QStringLiteral("The server answered with the HTTP status 500."));
        QCOMPARE(error.code(), OfflineError::Code::Unknown);
        QVERIFY(!fileText(error).isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestOfflineErrorTextRs)
#include "tst_offlineerrortext_rs.moc"
