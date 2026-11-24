// SPDX-License-Identifier: GPL-3.0-or-later
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QPointer>
#include <QQuickStyle>
#include <QScopeGuard>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::child;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::propOr;
using Testing::setProp;
using Testing::waitForProp;

/// A dialog of Kirigami that makes a binding loop prints a warning of Qt. The tests collect these warnings.
class TestUiDialogs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    static QStringList &loopMessages()
    {
        static QStringList messages;
        return messages;
    }

    static QtMessageHandler installHandler()
    {
        loopMessages().clear();
        return qInstallMessageHandler([](QtMsgType, const QMessageLogContext &, const QString &message) {
            if (message.contains(QLatin1String("Binding loop"))) {
                loopMessages() << message;
            }
        });
    }

private Q_SLOTS:
    void initTestCase()
    {
        QVERIFY(m_config.isValid());
    }

    /// The dialog of the page "Connect to server" exists from the start of the application, and it opens for an address
    /// without encryption.
    void theDialogOfAnAddressWithoutEncryptionMakesNoBindingLoop()
    {
        const QtMessageHandler previous = installHandler();
        auto restore = qScopeGuard([previous]() {
            qInstallMessageHandler(previous);
        });
        UiFixture fixture(m_config.filePath(QStringLiteral("plainhttp")));
        QVERIFY(fixture.load());
        // The page makes the dialog, and no parent of the page is a QObject parent of the window.
        QPointer<QObject> page;
        QTRY_VERIFY((page = fixture.window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>()) != nullptr);
        QPointer<QObject> dialog;
        QTRY_VERIFY((dialog = page->findChild<QObject *>(QStringLiteral("plainHttpDialog"))) != nullptr);
        invoke(fixture.sessionObject(), "connectToServer", QStringLiteral("Home"), fixture.server.url().toString(), fixture.server.user, fixture.server.password);
        QTRY_VERIFY(prop<bool>(fixture.sessionObject(), "awaitingPlainHttpConfirmation"));
        QTRY_VERIFY(dialog->property("opened").toBool());
        invoke(fixture.sessionObject(), "confirmPlainHttp");
        // The page leaves with the connection, and the dialog goes with it.
#if ARAEPLAY_UI_RUST
        constexpr int kSessionReady = BackendEnums::Ready;
#else
        constexpr int kSessionReady = Session::Ready;
#endif
        QVERIFY(QTest::qWaitFor([&fixture]() { return prop<int>(fixture.sessionObject(), "state") == kSessionReady; }, 15'000));
        QVERIFY2(loopMessages().isEmpty(), qPrintable(loopMessages().join(QLatin1Char('\n'))));
    }

    /// The dialog of the first folder choice opens and closes.
    void theFolderDialogOfTheOfflineFilesMakesNoBindingLoop()
    {
        const QtMessageHandler previous = installHandler();
        auto restore = qScopeGuard([previous]() {
            qInstallMessageHandler(previous);
        });
        UiFixture fixture(m_config.filePath(QStringLiteral("folder")));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        auto *dialog = fixture.window->findChild<QObject *>(QStringLiteral("offlineFolderDialog"));
        QVERIFY(dialog);
        QVERIFY(QMetaObject::invokeMethod(dialog, "open"));
        QTRY_VERIFY(dialog->property("opened").toBool());
        QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QVERIFY2(loopMessages().isEmpty(), qPrintable(loopMessages().join(QLatin1Char('\n'))));
    }

    /// The dialog of the sleep timer opens and closes.
    void theSleepTimerDialogMakesNoBindingLoop()
    {
        const QtMessageHandler previous = installHandler();
        auto restore = qScopeGuard([previous]() {
            qInstallMessageHandler(previous);
        });
        UiFixture fixture(m_config.filePath(QStringLiteral("sleeptimer")));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        auto *dialog = fixture.window->findChild<QObject *>(QStringLiteral("sleepTimerDialog"));
        QVERIFY(dialog);
        QVERIFY(QMetaObject::invokeMethod(dialog, "openDialog"));
        QTRY_VERIFY(dialog->property("opened").toBool());
        QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QVERIFY2(loopMessages().isEmpty(), qPrintable(loopMessages().join(QLatin1Char('\n'))));
    }

    /// The dialog of a bookmark opens and closes.
    void theBookmarkDialogMakesNoBindingLoop()
    {
        const QtMessageHandler previous = installHandler();
        auto restore = qScopeGuard([previous]() {
            qInstallMessageHandler(previous);
        });
        UiFixture fixture(m_config.filePath(QStringLiteral("bookmarkdialog")));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        auto *dialog = fixture.window->findChild<QObject *>(QStringLiteral("bookmarkDialog"));
        QVERIFY(dialog);
        QVERIFY(QMetaObject::invokeMethod(dialog, "openDialog"));
        QTRY_VERIFY(dialog->property("opened").toBool());
        QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QVERIFY2(loopMessages().isEmpty(), qPrintable(loopMessages().join(QLatin1Char('\n'))));
    }

    /// The dialog of a radio station opens and closes.
    void theRadioStationDialogMakesNoBindingLoop()
    {
        const QtMessageHandler previous = installHandler();
        auto restore = qScopeGuard([previous]() {
            qInstallMessageHandler(previous);
        });
        UiFixture fixture(m_config.filePath(QStringLiteral("radiodialog")));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("RadioPage"))));
        QPointer<QObject> page;
        QTRY_VERIFY((page = fixture.window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>()) != nullptr);
        auto *dialog = page->findChild<QObject *>(QStringLiteral("radioStationDialog"));
        QVERIFY(dialog);
        QVERIFY(QMetaObject::invokeMethod(dialog, "openAdd"));
        QTRY_VERIFY(dialog->property("opened").toBool());
        QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QVERIFY2(loopMessages().isEmpty(), qPrintable(loopMessages().join(QLatin1Char('\n'))));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiDialogs test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uidialogs.moc"
