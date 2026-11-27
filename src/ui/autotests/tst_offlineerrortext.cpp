// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_offlineerrortext.cpp. The texts come from the Rust rules (flutterplay_desktop, src/offline_text.rs)
// and the shim (src/ui/shim/offlinetexts.cpp). The case names are the names of the C++ test.
#include "flutterplay_desktop/src/offline_text.cxx.h"
#include "ui/shim/offlinetexts.h"

#include <KLocalizedString>

#include <QTest>

using namespace Flutterplay;

namespace
{
// The numbers of the offline rules (rust/crates/flutterplay-desktop/src/offline_text.rs).
enum class FileErrorCode : std::uint8_t {
    None = 0,
    Unknown = 1,
    DiskFull = 2,
    WriteError = 3,
    HttpError = 4,
    ServerError = 5,
    RefusedBody = 6,
    TooSmall = 7,
    Network = 8,
    Truncated = 9,
    Cancelled = 10,
    NotInLibrary = 11,
    Database = 12,
};

enum class PinErrorCode : std::uint8_t {
    None = 0,
    NoServer = 1,
    Busy = 2,
    Unreachable = 3,
    NotFound = 4,
    ServerError = 5,
    Database = 6,
};

enum class MoveErrorCode : std::uint8_t {
    None = 0,
    NotAbsolute = 1,
    SameFolder = 2,
    Nested = 3,
    NotUsable = 4,
    CopyFailed = 5,
    OldNotRemoved = 6,
};

enum class StopReasonCode : std::uint8_t {
    None = 0,
    NoServer = 1,
    NoStorage = 2,
    Moving = 3,
    NotAllowed = 4,
    UserPaused = 5,
    DiskFull = 6,
    WriteError = 7,
};

QString fileText(FileErrorCode code, std::int32_t status = 0)
{
    return Shim::offlineText(Flutterplay::OfflineRules::file_error_text(static_cast<std::uint8_t>(code), status), status);
}

QString pinText(PinErrorCode error)
{
    return Shim::offlineText(Flutterplay::OfflineRules::pin_error_text(static_cast<std::uint8_t>(error)), 0);
}

QString moveText(MoveErrorCode error)
{
    return Shim::offlineText(Flutterplay::OfflineRules::move_error_text(static_cast<std::uint8_t>(error)), 0);
}

QString stopText(StopReasonCode reason)
{
    return Shim::offlineText(Flutterplay::OfflineRules::stop_reason_text(static_cast<std::uint8_t>(reason)), 0);
}
} // namespace

class TestOfflineErrorTextRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void noErrorGivesNoText()
    {
        QVERIFY(fileText(FileErrorCode::None).isEmpty());
    }

    void everyCodeGivesAText()
    {
        for (const FileErrorCode code : {FileErrorCode::Unknown,
                                         FileErrorCode::DiskFull,
                                         FileErrorCode::WriteError,
                                         FileErrorCode::HttpError,
                                         FileErrorCode::ServerError,
                                         FileErrorCode::RefusedBody,
                                         FileErrorCode::TooSmall,
                                         FileErrorCode::Network,
                                         FileErrorCode::Truncated,
                                         FileErrorCode::Cancelled,
                                         FileErrorCode::NotInLibrary,
                                         FileErrorCode::Database}) {
            QVERIFY2(!fileText(code).isEmpty(), qPrintable(QString::number(static_cast<int>(code))));
        }
    }

    void everyPinErrorGivesATextExceptNoneAndBusy()
    {
        QVERIFY(pinText(PinErrorCode::None).isEmpty());
        QVERIFY(pinText(PinErrorCode::Busy).isEmpty());
        for (const PinErrorCode error : {PinErrorCode::NoServer, PinErrorCode::Unreachable, PinErrorCode::NotFound, PinErrorCode::ServerError, PinErrorCode::Database}) {
            QVERIFY2(!pinText(error).isEmpty(), qPrintable(QString::number(static_cast<int>(error))));
        }
    }

    void everyMoveErrorGivesATextExceptNone()
    {
        QVERIFY(moveText(MoveErrorCode::None).isEmpty());
        for (const MoveErrorCode error : {MoveErrorCode::NotAbsolute,
                                          MoveErrorCode::SameFolder,
                                          MoveErrorCode::Nested,
                                          MoveErrorCode::NotUsable,
                                          MoveErrorCode::CopyFailed,
                                          MoveErrorCode::OldNotRemoved}) {
            QVERIFY2(!moveText(error).isEmpty(), qPrintable(QString::number(static_cast<int>(error))));
        }
    }

    void onlyTheStopReasonsThatNeedTheUserGiveATextIt()
    {
        for (const StopReasonCode reason : {StopReasonCode::None, StopReasonCode::NoServer, StopReasonCode::Moving, StopReasonCode::NotAllowed, StopReasonCode::UserPaused}) {
            QVERIFY2(stopText(reason).isEmpty(), qPrintable(QString::number(static_cast<int>(reason))));
        }
        for (const StopReasonCode reason : {StopReasonCode::NoStorage, StopReasonCode::DiskFull, StopReasonCode::WriteError}) {
            QVERIFY2(!stopText(reason).isEmpty(), qPrintable(QString::number(static_cast<int>(reason))));
        }
    }

    void theHttpTextHasTheStatus()
    {
        QVERIFY(fileText(FileErrorCode::HttpError, 503).contains(QStringLiteral("503")));
    }

    void unknownCodeAndOutOfRangeGiveFallbackOrEmpty()
    {
        QVERIFY(!fileText(FileErrorCode::Unknown).isEmpty());
        QVERIFY(fileText(static_cast<FileErrorCode>(255)).isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestOfflineErrorTextRs)
#include "tst_offlineerrortext.moc"
