// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/appshortcuts.h"

#include <KLocalizedString>

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;
using namespace Qt::StringLiterals;

class TestAppShortcuts : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void defaultShortcutsMatchSpecification()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        AppShortcuts shortcuts(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig));

        QCOMPARE(shortcuts.rowCount(), 16);
        QCOMPARE(shortcuts.sequence(QStringLiteral("back")), QStringLiteral("Alt+Left"));
        QCOMPARE(shortcuts.sequence(QStringLiteral("home")), QStringLiteral("Alt+Home"));
        QCOMPARE(shortcuts.sequence(QStringLiteral("settings")), QStringLiteral("Ctrl+,"));
        QCOMPARE(shortcuts.sequence(QStringLiteral("sidePanel")), QStringLiteral("F9"));
        QCOMPARE(shortcuts.sequence(QStringLiteral("refresh")), QStringLiteral("F5"));
        QCOMPARE(shortcuts.sequence(QStringLiteral("focusSearch")), QStringLiteral("Ctrl+F"));

        for (const QString &id : {u"playPause"_s,
                                  u"next"_s,
                                  u"previous"_s,
                                  u"stop"_s,
                                  u"volumeUp"_s,
                                  u"volumeDown"_s,
                                  u"speedUp"_s,
                                  u"speedDown"_s,
                                  u"miniPlayer"_s,
                                  u"sleepTimer"_s}) {
            QCOMPARE(shortcuts.sequence(id), QString());
            QCOMPARE(shortcuts.defaultSequence(id), QString());
        }

        const QVariantList list = shortcuts.entries();
        QCOMPARE(list.size(), 16);
        const QVariantMap first = list.first().toMap();
        QCOMPARE(first.value(QStringLiteral("id")).toString(), QStringLiteral("back"));
        QCOMPARE(first.value(QStringLiteral("sequence")).toString(), QStringLiteral("Alt+Left"));
        QCOMPARE(first.value(QStringLiteral("defaultSequence")).toString(), QStringLiteral("Alt+Left"));
        QVERIFY(first.value(QStringLiteral("isDefault")).toBool());
    }

    void setClearPersistAndConflictHandling()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));

        {
            AppShortcuts shortcuts(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QSignalSpy changed(&shortcuts, &AppShortcuts::shortcutsChanged);
            QSignalSpy entriesChanged(&shortcuts, &AppShortcuts::entriesChanged);

            // Set a custom shortcut without conflict.
            QVERIFY(!shortcuts.setShortcut(QStringLiteral("playPause"), QStringLiteral("Ctrl+P")));
            QCOMPARE(shortcuts.playPause(), QStringLiteral("Ctrl+P"));
            QCOMPARE(changed.count(), 1);
            QCOMPARE(entriesChanged.count(), 1);

            // Assign a sequence already used by another action: clear the conflict and return true.
            QVERIFY(shortcuts.setShortcut(QStringLiteral("next"), QStringLiteral("Ctrl+P")));
            QCOMPARE(shortcuts.next(), QStringLiteral("Ctrl+P"));
            QCOMPARE(shortcuts.playPause(), QString());

            // Clear a shortcut that has a non-empty default.
            QVERIFY(!shortcuts.setShortcut(QStringLiteral("back"), QString()));
            QCOMPARE(shortcuts.back(), QString());
            QVERIFY(!shortcuts.data(shortcuts.index(0), AppShortcuts::IsDefaultRole).toBool());
        }

        {
            // Verify persistence across restarts.
            AppShortcuts reloaded(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QCOMPARE(reloaded.next(), QStringLiteral("Ctrl+P"));
            QCOMPARE(reloaded.playPause(), QString());
            QCOMPARE(reloaded.back(), QString());

            // Reset one shortcut back to its default.
            reloaded.resetShortcut(QStringLiteral("back"));
            QCOMPARE(reloaded.back(), QStringLiteral("Alt+Left"));
            QVERIFY(reloaded.data(reloaded.index(0), AppShortcuts::IsDefaultRole).toBool());
            QCOMPARE(reloaded.next(), QStringLiteral("Ctrl+P"));

            // Reset all shortcuts back to defaults.
            reloaded.resetAll();
            QCOMPARE(reloaded.next(), QString());
            QCOMPARE(reloaded.back(), QStringLiteral("Alt+Left"));
        }
    }

    void keySequenceFromEventIgnoresBareModifiers()
    {
        QCOMPARE(AppShortcuts::keySequenceFromEvent(Qt::Key_Shift, Qt::ShiftModifier), QString());
        QCOMPARE(AppShortcuts::keySequenceFromEvent(Qt::Key_Control, Qt::ControlModifier), QString());
        QCOMPARE(AppShortcuts::keySequenceFromEvent(Qt::Key_Alt, Qt::AltModifier), QString());
        QCOMPARE(AppShortcuts::keySequenceFromEvent(Qt::Key_Meta, Qt::MetaModifier), QString());
        QCOMPARE(AppShortcuts::keySequenceFromEvent(Qt::Key_AltGr, Qt::NoModifier), QString());
        QCOMPARE(AppShortcuts::keySequenceFromEvent(Qt::Key_CapsLock, Qt::NoModifier), QString());

        QCOMPARE(AppShortcuts::keySequenceFromEvent(Qt::Key_K, Qt::ControlModifier), QStringLiteral("Ctrl+K"));
        QCOMPARE(AppShortcuts::keySequenceFromEvent(Qt::Key_Left, Qt::AltModifier), QStringLiteral("Alt+Left"));
        QCOMPARE(AppShortcuts::keySequenceFromEvent(Qt::Key_F9, Qt::NoModifier), QStringLiteral("F9"));
        QCOMPARE(AppShortcuts::keySequenceFromEvent(Qt::Key_Backtab, Qt::ShiftModifier), QStringLiteral("Shift+Tab"));
    }
};

QTEST_MAIN(TestAppShortcuts)
#include "tst_appshortcuts.moc"
