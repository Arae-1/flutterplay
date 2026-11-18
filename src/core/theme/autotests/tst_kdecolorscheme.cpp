// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/theme/dynamiccolors.h"
#include "core/theme/kdecolorscheme.h"

#include <QSettings>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;

class TestKdeColorScheme : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void fileHasEverySetAndTheEffects()
    {
        const auto palette = DynamicColors::fromSource(qRgb(200, 60, 40));
        QVERIFY(palette.has_value());
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString path = dir.filePath(QStringLiteral("x.colors"));
        QFile file(path);
        QVERIFY(file.open(QIODevice::WriteOnly));
        file.write(KdeColorScheme::fileContent(palette->dark, QStringLiteral("test")));
        file.close();

        QSettings settings(path, QSettings::IniFormat);
        for (const char *set : {"View", "Window", "Button", "Selection", "Tooltip", "Complementary", "Header"}) {
            settings.beginGroup(QStringLiteral("Colors:%1").arg(QLatin1String(set)));
            for (const char *key : {"BackgroundNormal", "BackgroundAlternate", "ForegroundNormal", "ForegroundInactive", "ForegroundActive", "ForegroundLink",
                                    "ForegroundVisited", "ForegroundNegative", "ForegroundNeutral", "ForegroundPositive", "DecorationFocus", "DecorationHover"}) {
                QVERIFY2(settings.contains(QLatin1String(key)), set);
            }
            settings.endGroup();
        }
        const QStringList window = settings.value(QStringLiteral("Colors:Window/BackgroundNormal")).toStringList();
        const QRgb expected = palette->dark.window.background;
        QCOMPARE(window, (QStringList{QString::number(qRed(expected)), QString::number(qGreen(expected)), QString::number(qBlue(expected))}));
        QVERIFY(settings.value(QStringLiteral("ColorEffects:Disabled/ContrastAmount")).toDouble() > 0.0);
        QCOMPARE(settings.value(QStringLiteral("ColorEffects:Inactive/Enable")).toString(), QStringLiteral("false"));
    }

    void sameSchemeGivesSameFile()
    {
        const auto palette = DynamicColors::fromSource(qRgb(30, 120, 200));
        QVERIFY(palette.has_value());
        QCOMPARE(KdeColorScheme::fileContent(palette->light, QStringLiteral("a")), KdeColorScheme::fileContent(palette->light, QStringLiteral("a")));
        QVERIFY(KdeColorScheme::fileContent(palette->light, QStringLiteral("a")) != KdeColorScheme::fileContent(palette->dark, QStringLiteral("a")));
    }

    void paletteFollowsTheScheme()
    {
        const auto palette = DynamicColors::fromSource(qRgb(30, 120, 200));
        QVERIFY(palette.has_value());
        const QPalette result = KdeColorScheme::palette(palette->dark);
        QCOMPARE(result.color(QPalette::Window).rgb(), palette->dark.window.background);
        QCOMPARE(result.color(QPalette::Base).rgb(), palette->dark.view.background);
        QCOMPARE(result.color(QPalette::Highlight).rgb(), palette->dark.selection.background);
        QCOMPARE(result.color(QPalette::HighlightedText).rgb(), palette->dark.selection.text);
        QCOMPARE(result.color(QPalette::ToolTipBase).rgb(), palette->dark.tooltip.background);
        QVERIFY(result.color(QPalette::Disabled, QPalette::WindowText) != result.color(QPalette::Active, QPalette::WindowText));
    }
};

QTEST_APPLESS_MAIN(TestKdeColorScheme)
#include "tst_kdecolorscheme.moc"
