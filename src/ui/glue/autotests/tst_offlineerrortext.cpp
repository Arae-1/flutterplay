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
