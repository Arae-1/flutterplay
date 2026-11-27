// SPDX-License-Identifier: GPL-3.0-or-later
// The port of tst_appshortcuts to the Rust object AppShortcuts (crate flutterplay_desktop, src/app_shortcuts.rs). The cases keep their
// names. The C++ class keeps its own test (src/ui/glue/autotests/tst_appshortcuts.cpp). The contract (AppShortcuts.json) is compared too.
#include "flutterplay_desktop/src/app_shortcuts.cxxqt.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/shortcutparts.h"

#include <KLocalizedString>
#include <KSharedConfig>

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QModelIndex>
#include <QObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Flutterplay;
using namespace Qt::StringLiterals;
using Shortcuts = Flutterplay::Rust::AppShortcuts;

namespace
{
/// The roles of the rows (Qt::UserRole + 1 and the next four numbers).
enum Role { IdRole = 257, LabelRole, SequenceRole, DefaultSequenceRole, IsDefaultRole };

QString sequenceOf(const Shortcuts &shortcuts, const char *name)
{
    return shortcuts.property(name).toString();
}
} // namespace

class TestAppShortcutsRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void defaultShortcutsMatchSpecification()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        QObject owner;
        Shortcuts *shortcuts = Shim::makeAppShortcuts(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig), &owner);

        QCOMPARE(shortcuts->rowCount(QModelIndex()), 16);
        QCOMPARE(sequenceOf(*shortcuts, "back"), QStringLiteral("Alt+Left"));
        QCOMPARE(sequenceOf(*shortcuts, "home"), QStringLiteral("Alt+Home"));
        QCOMPARE(sequenceOf(*shortcuts, "settings"), QStringLiteral("Ctrl+,"));
        QCOMPARE(sequenceOf(*shortcuts, "sidePanel"), QStringLiteral("F9"));
        QCOMPARE(sequenceOf(*shortcuts, "refresh"), QStringLiteral("F5"));
        QCOMPARE(sequenceOf(*shortcuts, "focusSearch"), QStringLiteral("Ctrl+F"));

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
            QCOMPARE(shortcuts->sequence(id), QString());
            QCOMPARE(shortcuts->defaultSequence(id), QString());
        }

        const QVariantList list = shortcuts->property("entries").toList();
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
            QObject owner;
            Shortcuts *shortcuts = Shim::makeAppShortcuts(KSharedConfig::openConfig(file, KConfig::SimpleConfig), &owner);
            QSignalSpy changed(shortcuts, &Shortcuts::shortcutsChanged);
            QSignalSpy entriesChanged(shortcuts, &Shortcuts::entriesChanged);

            // Set a custom shortcut without conflict.
            QVERIFY(!shortcuts->setShortcut(QStringLiteral("playPause"), QStringLiteral("Ctrl+P")));
            QCOMPARE(sequenceOf(*shortcuts, "playPause"), QStringLiteral("Ctrl+P"));
            QCOMPARE(changed.count(), 1);
            QCOMPARE(entriesChanged.count(), 1);

            // Assign a sequence already used by another action: clear the conflict and return true.
            QVERIFY(shortcuts->setShortcut(QStringLiteral("next"), QStringLiteral("Ctrl+P")));
            QCOMPARE(sequenceOf(*shortcuts, "next"), QStringLiteral("Ctrl+P"));
            QCOMPARE(sequenceOf(*shortcuts, "playPause"), QString());

            // Clear a shortcut that has a non-empty default.
            QVERIFY(!shortcuts->setShortcut(QStringLiteral("back"), QString()));
            QCOMPARE(sequenceOf(*shortcuts, "back"), QString());
            QVERIFY(!shortcuts->data(shortcuts->index(0), IsDefaultRole).toBool());
        }

        {
            // Verify persistence across restarts.
            QObject owner;
            Shortcuts *reloaded = Shim::makeAppShortcuts(KSharedConfig::openConfig(file, KConfig::SimpleConfig), &owner);
            QCOMPARE(sequenceOf(*reloaded, "next"), QStringLiteral("Ctrl+P"));
            QCOMPARE(sequenceOf(*reloaded, "playPause"), QString());
            QCOMPARE(sequenceOf(*reloaded, "back"), QString());

            // Reset one shortcut back to its default.
            reloaded->resetShortcut(QStringLiteral("back"));
            QCOMPARE(sequenceOf(*reloaded, "back"), QStringLiteral("Alt+Left"));
            QVERIFY(reloaded->data(reloaded->index(0), IsDefaultRole).toBool());
            QCOMPARE(sequenceOf(*reloaded, "next"), QStringLiteral("Ctrl+P"));

            // Reset all shortcuts back to defaults.
            reloaded->resetAll();
            QCOMPARE(sequenceOf(*reloaded, "next"), QString());
            QCOMPARE(sequenceOf(*reloaded, "back"), QStringLiteral("Alt+Left"));
        }
    }

    void keySequenceFromEventIgnoresBareModifiers()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        QObject owner;
        Shortcuts *shortcuts = Shim::makeAppShortcuts(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig), &owner);
        QCOMPARE(shortcuts->keySequenceFromEvent(Qt::Key_Shift, Qt::ShiftModifier), QString());
        QCOMPARE(shortcuts->keySequenceFromEvent(Qt::Key_Control, Qt::ControlModifier), QString());
        QCOMPARE(shortcuts->keySequenceFromEvent(Qt::Key_Alt, Qt::AltModifier), QString());
        QCOMPARE(shortcuts->keySequenceFromEvent(Qt::Key_Meta, Qt::MetaModifier), QString());
        QCOMPARE(shortcuts->keySequenceFromEvent(Qt::Key_AltGr, Qt::NoModifier), QString());
        QCOMPARE(shortcuts->keySequenceFromEvent(Qt::Key_CapsLock, Qt::NoModifier), QString());

        QCOMPARE(shortcuts->keySequenceFromEvent(Qt::Key_K, Qt::ControlModifier), QStringLiteral("Ctrl+K"));
        QCOMPARE(shortcuts->keySequenceFromEvent(Qt::Key_Left, Qt::AltModifier), QStringLiteral("Alt+Left"));
        QCOMPARE(shortcuts->keySequenceFromEvent(Qt::Key_F9, Qt::NoModifier), QStringLiteral("F9"));
        QCOMPARE(shortcuts->keySequenceFromEvent(Qt::Key_Backtab, Qt::ShiftModifier), QStringLiteral("Shift+Tab"));
    }

    /// The Rust object has the contract of the C++ class (the file of the type).
    void theContractOfAppShortcutsStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/AppShortcuts.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "AppShortcuts.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        const QJsonObject roles = golden.take(QStringLiteral("roles")).toObject();
        golden.remove(QStringLiteral("qml"));
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Shortcuts::staticMetaObject)).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));

        // The roles of the rows: the names and the numbers of the contract.
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        QObject owner;
        Shortcuts *shortcuts = Shim::makeAppShortcuts(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig), &owner);
        QJsonObject actualRoles;
        const QHash<int, QByteArray> names = shortcuts->roleNames();
        for (auto it = names.cbegin(); it != names.cend(); ++it) {
            actualRoles.insert(QString::fromLatin1(it.value()), it.key());
        }
        QCOMPARE(QJsonDocument(actualRoles).toJson(), QJsonDocument(roles).toJson());
    }
};

QTEST_GUILESS_MAIN(TestAppShortcutsRs)
#include "tst_appshortcuts.moc"
