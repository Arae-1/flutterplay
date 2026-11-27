// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_equalizerobject.cpp to the Rust object Equalizer (crate flutterplay_desktop, module equalizer). The
// case names are the same as in the C++ test. The object shows a change at once and sends it to the core; the test checks the core's
// state through the test hook equalizer_core_is (the core keeps its own test of the commands that reach the player). The cases without a
// core run the object alone. The contract case compares the metaobject with Equalizer.json.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/equalizer.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"

#include <KLocalizedString>

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <array>
#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
using State = Backend::BackendState;

// The numbers of the core (EqSettings in flutterplay_platform).
constexpr int kBands = 10;
constexpr double kMaxPreampDb = 12.0;

QVariantList gainsOf(const Rust::Equalizer &equalizer)
{
    return equalizer.gainsList();
}

double gainAt(const Rust::Equalizer &equalizer, int band)
{
    return gainsOf(equalizer).at(band).toDouble();
}

/// The number of entries of the list of presets that are built in.
int builtInCount(const Rust::Equalizer &equalizer)
{
    int count = 0;
    for (const QVariant &entry : equalizer.presetsList()) {
        count += entry.toMap().value(QStringLiteral("builtIn")).toBool() ? 1 : 0;
    }
    return count;
}
} // namespace

class TestEqualizerObjectRs : public QObject
{
    Q_OBJECT

private:
    std::unique_ptr<QTemporaryDir> m_data;
    std::unique_ptr<QTemporaryDir> m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    std::unique_ptr<Backend> m_session;

    /// Start the core of the test application on the folders of the case, and wait until the first sync ends.
    void startApp(FakeNavidrome &server)
    {
        stop_test_app();
        const std::string data = m_data->path().toStdString();
        const std::string cache = m_cache->path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        m_session = std::make_unique<Backend>();
        m_session->start();
        m_session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        m_session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(m_session->getState(), State::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!m_session->getSyncing(), 30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void init()
    {
        m_data = std::make_unique<QTemporaryDir>();
        m_cache = std::make_unique<QTemporaryDir>();
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        m_session.reset();
        stop_test_app();
    }

    void startsFlatAndOff()
    {
        Rust::Equalizer equalizer;
        QVERIFY(!equalizer.enabledValue());
        QCOMPARE(equalizer.preampValue(), 0.0);
        QVERIFY(equalizer.autoHeadroomValue());
        QCOMPARE(gainsOf(equalizer).size(), kBands);
        QCOMPARE(equalizer.currentPresetId(), QStringLiteral("flat"));
        QCOMPARE(equalizer.bandLabelList().size(), kBands);
        QVERIFY(equalizer.presetsList().size() >= 5);
    }

    void changesReachThePlayer()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        startApp(server);
        Rust::Equalizer equalizer;
        QSignalSpy changed(&equalizer, &Rust::Equalizer::settingsChanged);
        equalizer.setEnabled(true);
        equalizer.setGain(3, 4.5);
        equalizer.setPreampDb(-2.0);
        equalizer.setAutoHeadroom(false);
        QCOMPARE(changed.count(), 4);
        QVERIFY(equalizer.enabledValue());
        QCOMPARE(gainAt(equalizer, 3), 4.5);
        QCOMPARE(equalizer.preampValue(), -2.0);
        // The core has the values: it sends them back as its state.
        const std::array<double, kBands> gains{0, 0, 0, 4.5, 0, 0, 0, 0, 0, 0};
        QTRY_VERIFY(equalizer_core_is(true, false, -2.0, ::rust::Slice<const double>(gains.data(), gains.size())));
        // The same value is no change.
        equalizer.setGain(3, 4.5);
        QCOMPARE(changed.count(), 4);
    }

    void valuesStayInTheirRanges()
    {
        Rust::Equalizer equalizer;
        equalizer.setGain(0, 50.0);
        equalizer.setGain(1, -50.0);
        equalizer.setPreampDb(99.0);
        QCOMPARE(gainAt(equalizer, 0), equalizer.getMaxGainDb());
        QCOMPARE(gainAt(equalizer, 1), equalizer.getMinGainDb());
        QCOMPARE(equalizer.preampValue(), kMaxPreampDb);
        // A band that does not exist does nothing.
        QSignalSpy changed(&equalizer, &Rust::Equalizer::settingsChanged);
        equalizer.setGain(-1, 3.0);
        equalizer.setGain(kBands, 3.0);
        QCOMPARE(changed.count(), 0);
    }

    void headroomFollowsTheGains()
    {
        Rust::Equalizer equalizer;
        QCOMPARE(equalizer.headroomValue(), 0.0);
        equalizer.setGain(5, 6.0);
        QVERIFY(equalizer.headroomValue() > 5.5);
    }

    void aPresetSetsTheGainsAndKeepsTheSwitch()
    {
        Rust::Equalizer equalizer;
        equalizer.setEnabled(true);
        equalizer.applyPreset(QStringLiteral("bass-boost"));
        QCOMPARE(equalizer.currentPresetId(), QStringLiteral("bass-boost"));
        QVERIFY(equalizer.enabledValue());
        QCOMPARE(gainAt(equalizer, 0), 6.0);
        // A change of one gain leaves the preset. The current preset is empty then.
        equalizer.setGain(9, 3.0);
        QVERIFY(equalizer.currentPresetId().isEmpty());
        equalizer.applyPreset(QStringLiteral("flat"));
        QCOMPARE(equalizer.currentPresetId(), QStringLiteral("flat"));
        // A preset that does not exist does nothing.
        QSignalSpy changed(&equalizer, &Rust::Equalizer::settingsChanged);
        equalizer.applyPreset(QStringLiteral("nothing"));
        QCOMPARE(changed.count(), 0);
    }

    void userPresetsCanBeSavedAndDeleted()
    {
        Rust::Equalizer equalizer;
        equalizer.setGain(2, 5.0);
        equalizer.setPreampDb(-1.5);
        QSignalSpy presetsChanged(&equalizer, &Rust::Equalizer::presetsChanged);
        const int builtIn = builtInCount(equalizer);
        QVERIFY(equalizer.savePreset(QStringLiteral("  My curve ")));
        QCOMPARE(presetsChanged.count(), 1);
        QCOMPARE(equalizer.currentPresetId(), QStringLiteral("user:My curve"));
        QCOMPARE(equalizer.presetsList().size(), builtIn + 1);
        const QVariantMap last = equalizer.presetsList().last().toMap();
        QCOMPARE(last.value(QStringLiteral("name")).toString(), QStringLiteral("My curve"));
        QVERIFY(!last.value(QStringLiteral("builtIn")).toBool());

        // The preset comes back after a change.
        equalizer.applyPreset(QStringLiteral("flat"));
        QVERIFY(equalizer.currentPresetId() == QStringLiteral("flat"));
        equalizer.applyPreset(QStringLiteral("user:My curve"));
        QCOMPARE(gainAt(equalizer, 2), 5.0);
        QCOMPARE(equalizer.preampValue(), -1.5);

        // The same name replaces the preset.
        equalizer.setGain(2, 6.0);
        QVERIFY(equalizer.savePreset(QStringLiteral("My curve")));
        QCOMPARE(equalizer.presetsList().size(), builtIn + 1);
        equalizer.applyPreset(QStringLiteral("flat"));
        equalizer.applyPreset(QStringLiteral("user:My curve"));
        QCOMPARE(gainAt(equalizer, 2), 6.0);

        equalizer.deletePreset(QStringLiteral("user:My curve"));
        QCOMPARE(equalizer.presetsList().size(), builtIn);
        QVERIFY(equalizer.currentPresetId().isEmpty());
        // The gains stay. A built-in preset cannot be deleted.
        QCOMPARE(gainAt(equalizer, 2), 6.0);
        const int count = equalizer.presetsList().size();
        equalizer.deletePreset(QStringLiteral("flat"));
        QCOMPARE(equalizer.presetsList().size(), count);
    }

    void aPresetNeedsAName()
    {
        Rust::Equalizer equalizer;
        QVERIFY(!equalizer.canSavePreset(QString()));
        QVERIFY(!equalizer.canSavePreset(QStringLiteral("   ")));
        QVERIFY(!equalizer.savePreset(QStringLiteral("")));
        // The name of a built-in preset is not free, with any case.
        QVERIFY(!equalizer.canSavePreset(QStringLiteral("Flat")));
        QVERIFY(!equalizer.canSavePreset(QStringLiteral("rock")));
        QVERIFY(!equalizer.savePreset(QStringLiteral("Bass boost")));
        QCOMPARE(equalizer.presetsList().size(), builtInCount(equalizer));
        QVERIFY(equalizer.canSavePreset(QStringLiteral("Flat plus")));
    }

    void thePlayerGetsTheSettingsBeforeItStarts()
    {
        // The object exists before the core runs: its values wait, and they go to the core when the core starts.
        Rust::Equalizer equalizer;
        equalizer.setEnabled(true);
        equalizer.setGain(4, 3.0);
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        startApp(server);
        const std::array<double, kBands> gains{0, 0, 0, 0, 3.0, 0, 0, 0, 0, 0};
        QTRY_VERIFY_WITH_TIMEOUT(equalizer_core_is(true, true, 0.0, ::rust::Slice<const double>(gains.data(), gains.size())), 15'000);
    }

    /// The Rust object has the contract of the C++ class (Equalizer.json: the properties, the methods, and the signals).
    void theContractOfEqualizerStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/Equalizer.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "Equalizer.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::Equalizer::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestEqualizerObjectRs)
#include "tst_equalizerobject.moc"
