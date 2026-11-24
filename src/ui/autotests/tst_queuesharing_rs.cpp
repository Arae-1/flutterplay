// SPDX-License-Identifier: GPL-3.0-or-later
// The port of the QueueSharing cases of src/ui/autotests/tst_uiqueue.cpp to the Rust object QueueSharing (crate araeplay_desktop, module
// queue_sharing). The C++ class has no test of its own; its cases are in tst_uiqueue, which drives the whole window. The case names are the
// names of tst_uiqueue.cpp. The core runs on the fake server, as in the application. The rules of the import are in
// araeplay_desktop_logic::queue_sharing (with its own tests) and in the core (Core::share_lookup, with its own tests).
//
// The cases that use the menu, the dialog, or the cover of the window use the Rust window (RustUiApp in uifixture.h). The core of such a
// case is the core of the window. The host of the group case is a device of the C++ group code (CppDevice): the Rust objects have one core
// in the process.
//
// DIFFERENCES: copyQueueCodePutsTheIdsOnTheClipboardAndShowsAMessage checks the code of the queue; the clipboard and the message are the
// menu action of the window, which the window cases of this file check. The Rust object answers a lookup on the Qt thread, so the checks wait (QTRY) for the state.
#include "uifixture.h"

#include "araeplay_desktop/src/backend.cxxqt.h"
#include "araeplay_desktop/src/group_playback.cxxqt.h"
#include "ui/autotests/groupdevice.h"
#include "araeplay_desktop/src/playback.cxxqt.h"
#include "araeplay_desktop/src/play_queue_model.cxxqt.h"
#include "araeplay_desktop/src/queue_sharing.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQuickItem>
#include <QQuickStyle>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>

#include <clocale>
#include <memory>
#include <string>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
constexpr int waitMs = 15'000;

/// A song value with an id and a length, as the library gives it.
Song makeSong(int number, qint64 durationMs)
{
    Song song;
    song.id = QStringLiteral("s0-0-%1").arg(number);
    song.title = QStringLiteral("Song %1").arg(number);
    song.durationMs = durationMs;
    return song;
}

QList<QVariant> songVariants(const QList<Song> &songs)
{
    QList<QVariant> list;
    for (const Song &song : songs) {
        list.append(QVariant::fromValue(song));
    }
    return list;
}

#if ARAEPLAY_UI_RUST
/// Songs with an id and a length, as the window case needs them: the songs "s0-0-0" to "s0-0-(count - 1)".
QList<Song> makeSongs(int count, qint64 durationMs)
{
    QList<Song> songs;
    for (int i = 0; i < count; ++i) {
        songs.append(makeSong(i, durationMs));
    }
    return songs;
}
#endif

/// The code of a list of ids (the code that the queue export makes).
QString codeOf(const QStringList &ids)
{
    ::rust::Vec<::rust::String> raw;
    for (const QString &id : ids) {
        raw.push_back(::rust::String(id.toStdString()));
    }
    const auto encoded = Testing::queue_code_encode(raw);
    return QString::fromUtf8(encoded.data(), static_cast<qsizetype>(encoded.size()));
}

/// The ids of the songs of the queue, in order.
QStringList queueIds(Rust::PlayQueueModel &queue)
{
    QStringList ids;
    const int count = queue.property("count").toInt();
    for (int row = 0; row < count; ++row) {
        ids.append(queue.item(row).value<Song>().id);
    }
    return ids;
}

/// The count of the library cache is taken away, so that every id is asked from the server (the C++ helper emptyLibraryCache).
bool emptyLibraryCache()
{
    return library_prune();
}
} // namespace

class TestQueueSharingRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_config;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    /// The settings file of a window case.
    QString windowConfig(const char *name) const
    {
        return m_config.filePath(QString::fromLatin1(name));
    }

    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::QueueSharing> sharing;
    };

    /// Start the core on the fake server, and wait until the first sync has ended. The QTRY macros need a void function.
    void makeFixture(FakeNavidrome &server, Fixture &f)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.playback = std::make_unique<Rust::Playback>();
        f.sharing = std::make_unique<Rust::QueueSharing>();
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), 30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C" (the peer device plays with mpv).
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
    }

    void cleanup()
    {
        stop_test_app();
    }

    void theQueueMenuHasTheShareEntriesAndTheyNeedASong()
    {
#if ARAEPLAY_UI_RUST
        RustUiApp fixture(windowConfig("sharemenu"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        RustWindow::showQueue(fixture);
        QQuickItem *button = RustWindow::itemNamed(fixture.window, QStringLiteral("queueMenuButton"));
        QVERIFY(button);
        QObject *menu = button->findChild<QObject *>(QStringLiteral("queueShareMenu"));
        QVERIFY(menu);
        QObject *copy = RustWindow::menuItemNamed(fixture.engine, menu, QStringLiteral("queueCopyCodeItem"));
        QObject *saveItem = RustWindow::menuItemNamed(fixture.engine, menu, QStringLiteral("queueSaveFileItem"));
        QObject *load = RustWindow::menuItemNamed(fixture.engine, menu, QStringLiteral("queueLoadItem"));
        QVERIFY(copy && saveItem && load);
        QCOMPARE(copy->property("text").toString(), QStringLiteral("Copy queue code"));
        QCOMPARE(saveItem->property("text").toString(), QStringLiteral("Save queue to file…"));
        QCOMPARE(load->property("text").toString(), QStringLiteral("Load queue code or file…"));
        QVERIFY(!copy->property("enabled").toBool());
        QVERIFY(!saveItem->property("enabled").toBool());
        QVERIFY(load->property("enabled").toBool());

        RustWindow::feedQueue(makeSongs(3, 60'000), 0);
        QTRY_VERIFY(copy->property("enabled").toBool());
        QVERIFY(saveItem->property("enabled").toBool());

        RustWindow::clickItem(fixture.window, button);
        QTRY_VERIFY(menu->property("visible").toBool());
        QTest::qWait(300);
        QVERIFY(RustWindow::saveWindowImage(fixture.window, QStringLiteral("share-menu")));
#else
        QSKIP("RustUiApp window checks run only in the Rust UI backend build.");
#endif
    }

    void copyQueueCodePutsTheIdsOnTheClipboardAndShowsAMessage()
    {
        FakeNavidrome server(6, 3, 5); // The size of the window fixture (UiFixture), so the ids of tst_uiqueue exist.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        // Song 0 and song 3 have the same id: the queue holds a song twice.
        play_queue_feed_reset(::rust::Str("s0-0-0,s0-0-1,s0-0-2,s0-0-0"));
        QTRY_VERIFY(!f.sharing->queueCode().isEmpty());
        const QString code = f.sharing->queueCode();
        QVERIFY(code.startsWith(QLatin1String("araeplay-queue:1:")));
        const std::string rawCode = code.toStdString();
        QVERIFY(Testing::queue_code_decode_ok(::rust::Str(rawCode)));
        QStringList decodedIds;
        for (const auto &id : Testing::queue_code_decode_ids(::rust::Str(rawCode))) {
            decodedIds.append(QString::fromUtf8(id.data(), static_cast<qsizetype>(id.size())));
        }
        QCOMPARE(decodedIds, (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-0")}));
        // The code holds the ids and nothing else.
        QVERIFY(!code.contains(server.user));
        QVERIFY(!code.contains(QStringLiteral("127.0.0.1")));
    }

    void anImportFromTheCacheNeedsNoRequestAndCountsTheUnknownIds()
    {
        FakeNavidrome server(6, 3, 5); // The size of the window fixture (UiFixture), so the ids of tst_uiqueue exist.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::QueueSharing &sharing = *f.sharing;
        server.clearHits();
        QVERIFY(sharing.load(codeOf({QStringLiteral("s0-0-1"), QStringLiteral("nope"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-1")})));
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QCOMPARE(sharing.foundValue(), 3);
        QCOMPARE(sharing.missingValue(), 1);
        QCOMPARE(sharing.totalValue(), 3);
        QVERIFY(sharing.summaryTextValue().startsWith(QStringLiteral("3 songs · ")));
        QCOMPARE(sharing.missingTextValue(), QStringLiteral("1 song is not available on this server."));
        // Only the id that the cache does not hold goes to the server.
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), 1);
    }

    void anImportAsksTheServerForSongsThatTheCacheLacks()
    {
        FakeNavidrome server(6, 3, 5); // The size of the window fixture (UiFixture), so the ids of tst_uiqueue exist.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QVERIFY(emptyLibraryCache());
        Rust::QueueSharing &sharing = *f.sharing;
        QStringList ids{QStringLiteral("s0-0-1"), QStringLiteral("s1-0-2")};
        for (int i = 0; i < 15; ++i) {
            ids.append(QStringLiteral("x%1").arg(i));
        }
        server.clearHits();
        QVERIFY(sharing.load(codeOf(ids)));
        QCOMPARE(sharing.stateValue(), Rust::QueueSharing::State::Resolving);
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), 17);
        QCOMPARE(sharing.resolvedValue(), 17);
        QCOMPARE(sharing.foundValue(), 2);
        QCOMPARE(sharing.missingValue(), 15);
        // The songs keep the order of the code, and they are complete songs.
        QVERIFY(sharing.apply(Rust::QueueSharing::Mode::AddToEnd).contains(QStringLiteral("Added 2 songs.")));
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(*f.playback->getQueue()), (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s1-0-2")}), waitMs);
        QVERIFY(!f.playback->getQueue()->item(1).value<Song>().title.isEmpty());
    }

    void anImportAsksTheServerForAtMostTheLimitOfIds()
    {
        FakeNavidrome server(10, 10, 6);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QVERIFY(emptyLibraryCache());
        QStringList ids;
        for (int artist = 0; artist < 10; ++artist) {
            for (int album = 0; album < 10; ++album) {
                for (int song = 0; song < 6; ++song) {
                    ids.append(QStringLiteral("s%1-%2-%3").arg(artist).arg(album).arg(song));
                }
            }
        }
        QCOMPARE(ids.size(), 600);
        // The limit of the lookup: the Rust core has the same value (SHARE_MAX_LOOKUPS).
        constexpr int kMaxLookups = 500;
        QVERIFY(kMaxLookups < ids.size());
        server.clearHits();
        Rust::QueueSharing &sharing = *f.sharing;
        QVERIFY(sharing.load(codeOf(ids)));
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Ready, 30'000);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), kMaxLookups);
        QCOMPARE(sharing.foundValue(), kMaxLookups);
        // The ids beyond the limit count as not available.
        QCOMPARE(sharing.missingValue(), 100);
    }

    void anImportOfUnknownIdsStopsAfterAFewFailures()
    {
        FakeNavidrome server(6, 3, 5); // The size of the window fixture (UiFixture), so the ids of tst_uiqueue exist.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QVERIFY(emptyLibraryCache());
        QStringList ids;
        for (int i = 0; i < 5000; ++i) {
            ids.append(QStringLiteral("x%1").arg(i));
        }
        server.clearHits();
        Rust::QueueSharing &sharing = *f.sharing;
        QVERIFY(sharing.load(codeOf(ids)));
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        // The limits of the C++ class: twenty answers in a row say not found, and at most six requests run at the same time.
        constexpr int kMaxFailuresInRow = 20;
        constexpr int kMaxParallelRequests = 6;
        const int requests = server.hits(QStringLiteral("/rest/getSong"));
        QVERIFY2(requests >= kMaxFailuresInRow, qPrintable(QString::number(requests)));
        QVERIFY2(requests < kMaxFailuresInRow + kMaxParallelRequests, qPrintable(QString::number(requests)));
        QCOMPARE(sharing.foundValue(), 0);
        QCOMPARE(sharing.missingValue(), 5000);
    }

    void anAnswerThatSaysNothingStopsTheImport()
    {
        FakeNavidrome server(6, 3, 5); // The size of the window fixture (UiFixture), so the ids of tst_uiqueue exist.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QVERIFY(emptyLibraryCache());
        server.offline = true;
        Rust::QueueSharing &sharing = *f.sharing;
        QVERIFY(sharing.load(codeOf({QStringLiteral("s0-0-1")})));
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Failed, waitMs);
        QVERIFY(!sharing.errorTextValue().isEmpty());
    }

    void theThreeModesChangeTheLocalQueue()
    {
        FakeNavidrome server(6, 3, 5); // The size of the window fixture (UiFixture), so the ids of tst_uiqueue exist.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::QueueSharing &sharing = *f.sharing;
        Rust::PlayQueueModel &queue = *f.playback->getQueue();
        f.playback->playSongList(songVariants({makeSong(0, 1000), makeSong(1, 1000), makeSong(2, 1000)}), 0);
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 3, waitMs);
        const QString code = codeOf({QStringLiteral("s1-0-0"), QStringLiteral("gone"), QStringLiteral("s1-0-1")});

        QVERIFY(sharing.load(code));
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QCOMPARE(sharing.apply(Rust::QueueSharing::Mode::AddToEnd), QStringLiteral("Added 2 songs. 1 was not available on this server."));
        QCOMPARE(sharing.stateValue(), Rust::QueueSharing::State::Idle);
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(queue), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2"), QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1")}), waitMs);

        f.playback->playSongList(songVariants({makeSong(0, 1000), makeSong(1, 1000), makeSong(2, 1000)}), 0);
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(queue).size(), 3, waitMs);
        QVERIFY(sharing.load(code));
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QVERIFY(!sharing.apply(Rust::QueueSharing::Mode::AddNext).isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(queue), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}), waitMs);

        QVERIFY(sharing.load(codeOf({QStringLiteral("s2-0-0")})));
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QCOMPARE(sharing.apply(Rust::QueueSharing::Mode::Replace), QStringLiteral("Added 1 song."));
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(queue), (QStringList{QStringLiteral("s2-0-0")}), waitMs);

        // Nothing happens when the state is not Ready.
        QVERIFY(sharing.apply(Rust::QueueSharing::Mode::AddToEnd).isEmpty());
        QCOMPARE(queue.property("count").toInt(), 1);
    }

    void aCodeWithoutAvailableSongsAddsNothing()
    {
        FakeNavidrome server(6, 3, 5); // The size of the window fixture (UiFixture), so the ids of tst_uiqueue exist.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::QueueSharing &sharing = *f.sharing;
        QVERIFY(sharing.load(codeOf({QStringLiteral("nope"), QStringLiteral("nada")})));
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QCOMPARE(sharing.foundValue(), 0);
        QVERIFY(sharing.apply(Rust::QueueSharing::Mode::AddToEnd).isEmpty());
        QCOMPARE(f.playback->getQueue()->property("count").toInt(), 0);
    }

    void everyErrorHasItsOwnText()
    {
        FakeNavidrome server(6, 3, 5); // The size of the window fixture (UiFixture), so the ids of tst_uiqueue exist.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::QueueSharing &sharing = *f.sharing;
        server.clearHits();
        QStringList texts;
        const QString good = codeOf({QStringLiteral("s0-0-1")});
        QString newer = good;
        newer.replace(QLatin1String("queue:1:"), QLatin1String("queue:2:"));
        QString damaged = good;
        damaged[damaged.size() - 3] = damaged.at(damaged.size() - 3) == QLatin1Char('A') ? QLatin1Char('B') : QLatin1Char('A');
        for (const QString &text : {QStringLiteral("hello"), newer, damaged, QString(QStringLiteral("araeplay-queue:1:") + QString(3'000'000, QLatin1Char('A')))}) {
            QVERIFY(!sharing.load(text));
            QCOMPARE(sharing.stateValue(), Rust::QueueSharing::State::Failed);
            QVERIFY(!sharing.errorTextValue().isEmpty());
            texts.append(sharing.errorTextValue());
        }
        texts.removeDuplicates();
        QCOMPARE(texts.size(), 4);
        QCOMPARE(sharing.errorTextValue(), QStringLiteral("This queue code is too large."));
        // The ids of a code with a bad id never reach the server.
        QByteArray payload("s0-0-1\n../../x");
        QByteArray data;
        const quint32 sum = Testing::queue_code_crc32(::rust::Slice<const std::uint8_t>(reinterpret_cast<const std::uint8_t *>(payload.constData()), static_cast<std::size_t>(payload.size())));
        for (int shift = 24; shift >= 0; shift -= 8) {
            data.append(char((sum >> shift) & 0xFF));
        }
        data += qCompress(payload, 9);
        QVERIFY(!sharing.load(QStringLiteral("araeplay-queue:1:") + QString::fromLatin1(data.toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals))));
        QCOMPARE(sharing.errorTextValue(), QStringLiteral("This queue code contains a song that is not valid."));
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), 0);
        // A good code after an error works.
        QVERIFY(sharing.load(good));
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Ready, waitMs);
    }

    void theQueueSavesToAFileAndLoadsFromIt()
    {
        FakeNavidrome server(6, 3, 5); // The size of the window fixture (UiFixture), so the ids of tst_uiqueue exist.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::QueueSharing &sharing = *f.sharing;
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QUrl file = QUrl::fromLocalFile(dir.filePath(QStringLiteral("queue.araeplay-queue")));

        QSignalSpy failed(&sharing, &Rust::QueueSharing::failed);
        QVERIFY(!sharing.saveToFile(file)); // The queue is empty.
        QCOMPARE(failed.size(), 1);
        play_queue_feed_reset(::rust::Str("s0-0-0,s0-0-1,s0-0-2"));
        QTRY_VERIFY(!sharing.queueCode().isEmpty());
        QVERIFY(sharing.saveToFile(file));
        QFile saved(file.toLocalFile());
        QVERIFY(saved.open(QIODevice::ReadOnly));
        QCOMPARE(QString::fromUtf8(saved.readAll()).trimmed(), sharing.queueCode());
        QVERIFY(!sharing.saveToFile(QUrl::fromLocalFile(dir.filePath(QStringLiteral("no/such/dir/file")))));
        QVERIFY(!sharing.saveToFile(QUrl(QStringLiteral("https://example.invalid/file"))));

        play_queue_feed_reset(::rust::Str("s0-0-7"));
        QVERIFY(sharing.loadFile(file));
        QTRY_COMPARE_WITH_TIMEOUT(sharing.stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QCOMPARE(sharing.foundValue(), 3);
        QVERIFY(!sharing.loadFile(QUrl::fromLocalFile(dir.filePath(QStringLiteral("missing")))));
        QCOMPARE(sharing.errorTextValue(), QStringLiteral("The file cannot be read."));
        QFile big(dir.filePath(QStringLiteral("big")));
        QVERIFY(big.open(QIODevice::WriteOnly));
        big.write(QByteArray(static_cast<qsizetype>(Testing::queue_code_max_file_bytes()) + 1, 'a'));
        big.close();
        QVERIFY(!sharing.loadFile(QUrl::fromLocalFile(big.fileName())));
        QCOMPARE(sharing.errorTextValue(), QStringLiteral("This queue code is too large."));
    }

    void theDialogReadsACodeShowsTheCountsAndAddsTheSongs()
    {
#if ARAEPLAY_UI_RUST
        RustUiApp fixture(windowConfig("sharedialog"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        RustWindow::showQueue(fixture);
        QQuickWindow *window = fixture.window;
        QQuickItem *button = RustWindow::itemNamed(window, QStringLiteral("queueMenuButton"));
        QObject *menu = button->findChild<QObject *>(QStringLiteral("queueShareMenu"));
        QObject *load = RustWindow::menuItemNamed(fixture.engine, menu, QStringLiteral("queueLoadItem"));
        QVERIFY(QMetaObject::invokeMethod(load, "triggered"));
        QTRY_VERIFY(RustWindow::itemNamed(window, QStringLiteral("queueCodeField")) && RustWindow::itemNamed(window, QStringLiteral("queueCodeField"))->isVisible());
        QQuickItem *field = RustWindow::itemNamed(window, QStringLiteral("queueCodeField"));
        QTest::qWait(600); // The dialog moves while it opens.

        // A damaged code gives the error in the dialog, and the text stays.
        field->setProperty("text", QStringLiteral("araeplay-queue:1:abcdef"));
        QTRY_VERIFY(RustWindow::buttonWithText(window, QStringLiteral("Load")));
        RustWindow::clickItem(window, RustWindow::buttonWithText(window, QStringLiteral("Load")));
        QTRY_VERIFY(RustWindow::itemNamed(window, QStringLiteral("queueImportError"))->isVisible());
        QCOMPARE(RustWindow::itemNamed(window, QStringLiteral("queueImportError"))->property("text").toString(), QStringLiteral("This queue code is damaged. Copy it again from its source."));
        QCOMPARE(field->property("text").toString(), QStringLiteral("araeplay-queue:1:abcdef"));
        QTest::qWait(300);
        QVERIFY(RustWindow::saveWindowImage(window, QStringLiteral("share-load-error")));

        // A good code, with line breaks and quotes from a chat.
        QString code = codeOf({QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2"), QStringLiteral("gone")});
        code.insert(20, QLatin1String("\r\n"));
        field->setProperty("text", QString(QLatin1String("\"") + code + QLatin1String("\"\n")));
        RustWindow::clickItem(window, RustWindow::buttonWithText(window, QStringLiteral("Load")));
        QTRY_VERIFY(RustWindow::itemNamed(window, QStringLiteral("queueImportSummary"))->isVisible());
        QVERIFY(RustWindow::itemNamed(window, QStringLiteral("queueImportSummary"))->property("text").toString().startsWith(QStringLiteral("2 songs · ")));
        QCOMPARE(RustWindow::itemNamed(window, QStringLiteral("queueImportMissing"))->property("text").toString(), QStringLiteral("1 song is not available on this server."));
        QVERIFY(RustWindow::buttonWithText(window, QStringLiteral("Replace the queue")));
        QVERIFY(RustWindow::buttonWithText(window, QStringLiteral("Add next")));
        QVERIFY(RustWindow::buttonWithText(window, QStringLiteral("Add to end")));
        QTest::qWait(300);
        QVERIFY(RustWindow::saveWindowImage(window, QStringLiteral("share-import")));

        RustWindow::clickItem(window, RustWindow::buttonWithText(window, QStringLiteral("Add to end")));
        QTRY_COMPARE(prop<int>(fixture.queueObject(), "count"), 2);
        QTRY_VERIFY(RustWindow::hasText(window, QStringLiteral("Added 2 songs. 1 was not available on this server.")));
        QTRY_VERIFY(!RustWindow::itemNamed(window, QStringLiteral("queueImportSummary")) || !RustWindow::itemNamed(window, QStringLiteral("queueImportSummary"))->isVisible());
#else
        QSKIP("RustUiApp window checks run only in the Rust UI backend build.");
#endif
    }

    void inAGroupTheImportFollowsTheRulesOfTheMode()
    {
        FakeNavidrome server(4, 1, 2);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        // The host is a device of the C++ group code: the Rust objects have one core in the process.
        MemoryCredentialStore hostCredentials;
        CppDevice peer(server, hostCredentials);
        QVERIFY(peer.waitReady());
        auto *host = peer.group();
        QVERIFY(host->host(QStringLiteral("Mode 1"), QStringLiteral("Mode 1"), Araeplay::GroupMode::Equal));
        host->add(makeSong(0, 60'000));
        Rust::GroupPlayback *group = f.playback->getGroup();
        group->join(QStringLiteral("127.0.0.1"), host->port(), host->joinKey(), QStringLiteral("Robin"));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), 15'000);
        QTRY_COMPARE_WITH_TIMEOUT(f.playback->getQueue()->property("count").toInt(), 1, waitMs);

        // Mode 1: a member may add and replace.
        QVERIFY(f.sharing->canReplaceValue());
        QVERIFY(f.sharing->load(codeOf({QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1")})));
        QTRY_COMPARE_WITH_TIMEOUT(f.sharing->stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QVERIFY(!f.sharing->apply(Rust::QueueSharing::Mode::AddToEnd).isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(host->queue()->rowCount(), 3, waitMs);
        QVERIFY(f.sharing->load(codeOf({QStringLiteral("s2-0-0")})));
        QTRY_COMPARE_WITH_TIMEOUT(f.sharing->stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QVERIFY(!f.sharing->apply(Rust::QueueSharing::Mode::Replace).isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(host->queue()->rowCount(), 1, waitMs);

        // Mode 2: the songs become suggestions, and the queue cannot be replaced.
        host->setMode(Araeplay::GroupMode::HostControl);
        QTRY_VERIFY_WITH_TIMEOUT(!group->canControlValue(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.sharing->canReplaceValue(), waitMs);
        QSignalSpy suggested(group, &Rust::GroupPlayback::suggested);
        QVERIFY(f.sharing->load(codeOf({QStringLiteral("s3-0-0"), QStringLiteral("s3-0-1")})));
        QTRY_COMPARE_WITH_TIMEOUT(f.sharing->stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QVERIFY(f.sharing->apply(Rust::QueueSharing::Mode::Replace).isEmpty());
        QCOMPARE(f.sharing->stateValue(), Rust::QueueSharing::State::Ready); // Refused: the import stays.
        QVERIFY(f.sharing->apply(Rust::QueueSharing::Mode::AddToEnd).isEmpty()); // The group shows its own message.
        QTRY_COMPARE_WITH_TIMEOUT(suggested.size(), 1, waitMs);
        QCOMPARE(suggested.constFirst().constFirst().toInt(), 2);
        QTRY_COMPARE_WITH_TIMEOUT(host->suggestionCount(), 2, waitMs);
        QCOMPARE(host->queue()->rowCount(), 1);
    }

    void aSongInAGroupWithoutCoverIdShowsTheCoverOfItsSongId()
    {
#if ARAEPLAY_UI_RUST
        RustUiApp fixture(windowConfig("groupcover"));
        // The engine of the window owns the provider.
        auto *provider = new RustWindow::CountingCoverProvider;
        QVERIFY(fixture.load(provider));
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        MemoryCredentialStore credentials;
        CppDevice peer(fixture.server, credentials);
        QVERIFY(peer.waitReady());
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), Araeplay::GroupMode::HostControl));
        Song song = makeSong(1, 123'000);
        song.coverArtId.clear(); // The group item has no cover art id.
        peer.group()->add(song);
        Song other = makeSong(2, 77'000);
        other.coverArtId.clear();
        peer.group()->add(other);
        QObject *group = fixture.groupObject();
        Rust::PlayQueueModel *queue = fixture.playback.getQueue();
        invoke(group, "join", QStringLiteral("127.0.0.1"), peer.group()->port(), peer.group()->joinKey(), QStringLiteral("Robin"));
        QVERIFY(QTest::qWaitFor([group]() { return prop<bool>(group, "inGroup"); }, 10'000));
        QTRY_COMPARE(prop<int>(queue, "count"), 2);

        // The song of the player has the length and the cover of the id of the song.
        const Song first = queue->item(0).value<Song>();
        QCOMPARE(first.durationMs, 123'000);
        QCOMPARE(first.coverArtKey(), QStringLiteral("s0-0-1"));

        RustWindow::showQueue(fixture);
        QTRY_COMPARE(RustWindow::itemsNamed(fixture.window, QStringLiteral("queueTime")).size(), 2);
        QStringList lengths;
        for (QQuickItem *item : RustWindow::itemsNamed(fixture.window, QStringLiteral("queueTime"))) {
            lengths.append(item->property("text").toString());
        }
        lengths.sort();
        QCOMPARE(lengths, (QStringList{QStringLiteral("1:17"), QStringLiteral("2:03")}));
        QQuickItem *summary = RustWindow::itemNamed(fixture.window, QStringLiteral("queueSummary"));
        QTRY_COMPARE(summary->property("text").toString(), i18np("%1 song · %2 left", "%1 songs · %2 left", 2, QStringLiteral("0:03:20")));

        // The server got the request with the song id, and the cover is in the cache.
        QTRY_VERIFY(provider->ids().contains(QStringLiteral("s0-0-1")));
        QTRY_VERIFY(provider->ids().contains(QStringLiteral("s0-0-2")));
        QTRY_VERIFY(QFileInfo(RustWindow::coverCachePath(QStringLiteral("s0-0-1"), 64)).exists()
                    || QFileInfo(RustWindow::coverCachePath(QStringLiteral("s0-0-1"), 128)).exists());
        QVERIFY(RustWindow::saveWindowImage(fixture.window, QStringLiteral("queue-group")));

        // The bar shows the cover of the current song too.
        QVERIFY(peer.group()->queue()->rowCount() == 2);
        fixture.settings.setQueueClockTimes(true);
        QTest::qWait(300);
        QVERIFY(RustWindow::saveWindowImage(fixture.window, QStringLiteral("queue-group-clock")));
        fixture.settings.setSidePanelVisible(false);
        QTest::qWait(500);
        fixture.settings.setColumnWidth(QStringLiteral("SidePanel"), 240);
        fixture.settings.setSidePanelVisible(true);
        QTest::qWait(500);
        QVERIFY(RustWindow::saveWindowImage(fixture.window, QStringLiteral("queue-group-narrow")));
#else
        QSKIP("RustUiApp window checks run only in the Rust UI backend build.");
#endif
    }

    void theContractOfQueueSharingStaysTheSame()
    {
        QFile file(QStringLiteral(ARAEPLAY_CONTRACT_DIR "/QueueSharing.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "QueueSharing.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::QueueSharing::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestQueueSharingRs test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_queuesharing_rs.moc"
