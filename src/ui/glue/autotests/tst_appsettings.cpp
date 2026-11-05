// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/appsettings.h"

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;

class TestAppSettings : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void defaults()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        AppSettings settings(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig));
        QVERIFY(!settings.sidePanelVisible());
        QVERIFY(settings.sidePanelModule().isEmpty());
    }

    void remembersTheSidePanel()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QSignalSpy visibleSpy(&settings, &AppSettings::sidePanelVisibleChanged);
            QSignalSpy moduleSpy(&settings, &AppSettings::sidePanelModuleChanged);
            settings.setSidePanelVisible(true);
            settings.setSidePanelVisible(true);
            settings.setSidePanelModule(QStringLiteral("nowplaying"));
            QCOMPARE(visibleSpy.size(), 1);
            QCOMPARE(moduleSpy.size(), 1);
        }
        // Another object reads the file. The first object is gone, so only the file can hold the values.
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        AppSettings settings(second);
        QVERIFY(settings.sidePanelVisible());
        QCOMPARE(settings.sidePanelModule(), QStringLiteral("nowplaying"));
    }
};

QTEST_GUILESS_MAIN(TestAppSettings)
#include "tst_appsettings.moc"
