// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the speed button and its popup in the bar. The tests use the real QML of the application with the fake server, on the offscreen
// platform. A test acts as the user does: clicks on the button, on the slider, on the switch, and on the reset button.
#include "uifixture.h"

#if !ARAEPLAY_UI_RUST
#include "core/player/playbackcontroller.h"
#endif

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::child;
using Testing::EnumArg;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::setProp;

class TestUiSpeed : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    static QList<QQuickItem *> itemsBelow(QQuickItem *root)
    {
        QList<QQuickItem *> items;
        for (QQuickItem *child : root->childItems()) {
            items.append(child);
            items.append(itemsBelow(child));
        }
        return items;
    }

    /// The first item with an object name, also in the popup layer.
    static QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
    {
        const auto items = itemsBelow(window->contentItem());
        for (QQuickItem *item : items) {
            if (item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
    }

    static void clickAt(QQuickWindow *window, QQuickItem *item, double fractionX)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() * fractionX, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        clickAt(window, item, 0.5);
    }

    /// Start the window with the fake server and open the popup of the speed.
    struct Open {
        explicit Open(const QString &file)
            : fixture(file)
        {
        }
        UiFixture fixture;
        QQuickItem *button = nullptr;

        bool start()
        {
            if (!fixture.load()) {
                return false;
            }
            fixture.window->resize(1200, 800);
            return fixture.connectToServer() && fixture.activate();
        }
        QQuickWindow *window() const
        {
            return fixture.window;
        }
        QObject *controller()
        {
            return fixture.controllerObject();
        }
        double speed()
        {
            return prop<double>(controller(), "speed");
        }
        void setSpeed(double speed)
        {
            setProp(controller(), "speed", speed);
        }
        /// Lock the speed as a group does: the Rust controller takes the external sequencing from the group object.
        bool setGroupLocked(bool locked)
        {
#if ARAEPLAY_UI_RUST
            QObject *group = child(fixture.playbackObject(), "group");
            const auto inGroup = [this]() { return prop<bool>(child(fixture.playbackObject(), "group"), "inGroup"); };
            if (locked) {
                return invokeR<bool>(group, "host", QStringLiteral("Room"), QStringLiteral("Host"), EnumArg{groupModeTypeName, GroupMode::Equal})
                    && QTest::qWaitFor(inGroup, 15'000);
            }
            invoke(group, "leave");
            return QTest::qWaitFor([&inGroup]() { return !inGroup(); }, 15'000);
#else
            // The sequencing from outside is a C++ only member of the controller: QML cannot call it.
            qobject_cast<PlaybackController *>(controller())->setExternalSequencing(locked);
            return true;
#endif
        }
        bool openPopup()
        {
            button = itemNamed(window(), QStringLiteral("speedButton"));
            if (!button) {
                return false;
            }
            QTest::qWait(200); // The button gets its width for the new text.
            click(window(), button);
            return QTest::qWaitFor([this]() { return itemNamed(window(), QStringLiteral("speedSlider")) != nullptr && itemNamed(window(), QStringLiteral("speedSlider"))->isVisible(); }, 5000);
        }
    };

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void theButtonShowsTheSpeedOnlyWhenItIsNotNormal()
    {
        Open o(m_config.filePath(QStringLiteral("button")));
        QVERIFY(o.start());
        QQuickItem *button = itemNamed(o.window(), QStringLiteral("speedButton"));
        QVERIFY(button);
        QCOMPARE(button->property("text").toString(), QStringLiteral("Playback speed"));
        o.setSpeed(1.25);
        QTRY_COMPARE(button->property("text").toString(), QStringLiteral("1.25x"));
        o.setSpeed(2.0);
        QTRY_COMPARE(button->property("text").toString(), QStringLiteral("2x"));
        o.setSpeed(1.0);
        QTRY_COMPARE(button->property("text").toString(), QStringLiteral("Playback speed"));
    }

    void thePopupOpensWithTheValueAndTheSwitch()
    {
        Open o(m_config.filePath(QStringLiteral("open")));
        QVERIFY(o.start());
        o.setSpeed(0.75);
        QVERIFY(o.openPopup());
        QQuickItem *slider = itemNamed(o.window(), QStringLiteral("speedSlider"));
        QQuickItem *value = itemNamed(o.window(), QStringLiteral("speedValue"));
        QQuickItem *pitch = itemNamed(o.window(), QStringLiteral("pitchSwitch"));
        QVERIFY(slider && value && pitch);
        QCOMPARE(slider->property("from").toDouble(), 0.25);
        QCOMPARE(slider->property("to").toDouble(), 4.0);
        QCOMPARE(slider->property("value").toDouble(), 0.75);
        QCOMPARE(value->property("text").toString(), QStringLiteral("0.75x"));
        QCOMPARE(pitch->property("checked").toBool(), true);
        QVERIFY(itemNamed(o.window(), QStringLiteral("speedMark")));
    }

    void theSliderChangesTheSpeedAndSnapsToTheNormalSpeed()
    {
        Open o(m_config.filePath(QStringLiteral("slider")));
        QVERIFY(o.start());
        QVERIFY(o.openPopup());
        QQuickItem *slider = itemNamed(o.window(), QStringLiteral("speedSlider"));
        QVERIFY(slider);
        // The middle of the track is about 2. The click point is not exact because of the padding of the style.
        clickAt(o.window(), slider, 0.5);
        QTRY_VERIFY2(qAbs(o.speed() - 2.1) <= 0.4, qPrintable(QString::number(o.speed())));
        const double speed = o.speed();
        QCOMPARE(qRound(speed * 100) % 5, 0);
        QCOMPARE(itemNamed(o.window(), QStringLiteral("speedValue"))->property("text").toString(), QString::number(speed) + QLatin1Char('x'));
        // The mark of the normal speed is at 20% of the track. A click near it gives exactly 1.
        QVERIFY(itemNamed(o.window(), QStringLiteral("speedMark")));
        bool snapped = false;
        for (double fraction = 0.05; fraction < 0.4 && !snapped; fraction += 0.002) {
            clickAt(o.window(), slider, fraction);
            snapped = o.speed() == 1.0;
        }
        QVERIFY(snapped);
        QTRY_COMPARE(slider->property("value").toDouble(), 1.0);
    }

    void theKeysMoveTheSliderByOneStepAlsoNextToTheNormalSpeed()
    {
        Open o(m_config.filePath(QStringLiteral("keys")));
        QVERIFY(o.start());
        QVERIFY(o.openPopup());
        QQuickItem *slider = itemNamed(o.window(), QStringLiteral("speedSlider"));
        QVERIFY(slider);
        QVERIFY2(slider->property("value").toDouble() == 1.0, qPrintable(QString::number(slider->property("value").toDouble())));
        slider->forceActiveFocus();
        QTest::keyClick(o.window(), Qt::Key_Right);
        QTRY_COMPARE(o.speed(), 1.05);
        QTest::keyClick(o.window(), Qt::Key_Left);
        QTest::keyClick(o.window(), Qt::Key_Left);
        QTRY_COMPARE(o.speed(), 0.95);
    }

    void theResetButtonGoesBackToTheNormalSpeed()
    {
        Open o(m_config.filePath(QStringLiteral("reset")));
        QVERIFY(o.start());
        o.setSpeed(3.0);
        QVERIFY(o.openPopup());
        QQuickItem *reset = itemNamed(o.window(), QStringLiteral("speedReset"));
        QVERIFY(reset);
        QVERIFY(reset->isEnabled());
        click(o.window(), reset);
        QTRY_COMPARE(o.speed(), 1.0);
        QTRY_COMPARE(itemNamed(o.window(), QStringLiteral("speedSlider"))->property("value").toDouble(), 1.0);
        QTRY_VERIFY(!reset->isEnabled());
    }

    void theSwitchTogglesThePitchCorrection()
    {
        Open o(m_config.filePath(QStringLiteral("pitch")));
        QVERIFY(o.start());
        QVERIFY(o.openPopup());
        QQuickItem *pitch = itemNamed(o.window(), QStringLiteral("pitchSwitch"));
        QVERIFY(pitch);
        click(o.window(), pitch);
        QTRY_COMPARE(prop<bool>(o.controller(), "pitchCorrection"), false);
        click(o.window(), pitch);
        QTRY_COMPARE(prop<bool>(o.controller(), "pitchCorrection"), true);
    }

    void theButtonAndThePopupDoNotMoveWhenTheSpeedChanges()
    {
        Open o(m_config.filePath(QStringLiteral("jitter")));
        QVERIFY(o.start());
        QVERIFY(o.openPopup());
        QQuickItem *slider = itemNamed(o.window(), QStringLiteral("speedSlider"));
        QQuickItem *volume = itemNamed(o.window(), QStringLiteral("volumeSlider"));
        QVERIFY(slider && volume);
        const auto sceneX = [](QQuickItem *item) { return item->mapToScene(QPointF(0, 0)).x(); };
        // The start is 1x: the button has only an icon.
        const double buttonX = sceneX(o.button);
        const double buttonWidth = o.button->width();
        const double sliderX = sceneX(slider);
        const double sliderWidth = slider->width();
        const double volumeX = sceneX(volume);
        for (const double speed : {0.5, 1.25, 4.0, 0.25, 1.0, 2.0}) {
            o.setSpeed(speed);
            QTRY_COMPARE(slider->property("value").toDouble(), speed);
            QTest::qWait(50);
            const QByteArray label = QByteArray::number(speed);
            QVERIFY2(sceneX(o.button) == buttonX, label.constData());
            QVERIFY2(o.button->width() == buttonWidth, label.constData());
            QVERIFY2(sceneX(slider) == sliderX, label.constData());
            QVERIFY2(slider->width() == sliderWidth, label.constData());
            QVERIFY2(sceneX(volume) == volumeX, label.constData());
        }
    }

    void aGroupLocksTheButtonWithOneSentence()
    {
        Open o(m_config.filePath(QStringLiteral("group")));
        QVERIFY(o.start());
        o.setSpeed(1.5);
        QVERIFY(o.setGroupLocked(true));
        QQuickItem *button = itemNamed(o.window(), QStringLiteral("speedButton"));
        QVERIFY(button);
        QTRY_VERIFY(!button->isEnabled());
        QObject *tip = button->parentItem()->findChild<QObject *>(QStringLiteral("speedButtonTip"));
        QVERIFY(tip);
        QCOMPARE(tip->property("text").toString(), QStringLiteral("The speed is fixed while you listen together."));
        QVERIFY(o.setGroupLocked(false));
        QTRY_VERIFY(button->isEnabled());
        QCOMPARE(o.speed(), 1.5);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiSpeed test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uispeed.moc"
