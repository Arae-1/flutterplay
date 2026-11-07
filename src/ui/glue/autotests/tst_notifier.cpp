// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server, a fake sender, and a fake window state. No notification daemon is needed.
#include "core/player/clicktrack.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/annotations.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/autotests/fakenotificationsender.h"
#include "ui/glue/notifier.h"
#include "ui/glue/playback.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;
using Kind = NotificationSender::Kind;

class TestNotifier : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15'000;

    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    QTemporaryDir m_config;
    MemoryCredentialStore m_credentials;
    QByteArray m_wav;
    int m_configCounter = 0;

    struct Fixture {
        Fixture(TestNotifier *test, FakeNavidrome &server)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , playback(&session)
            , search(&session)
            , annotations(&session, &playback, &search)
            , settings(KSharedConfig::openConfig(test->m_config.filePath(QStringLiteral("rc%1").arg(++test->m_configCounter)), KConfig::SimpleConfig))
        {
            server.streamData = test->m_wav;
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!playback.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            session.start();
            session.connectToServer(QString(), server.url().toString(), server.user, server.password);
            session.confirmPlainHttp();
            QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);

            auto fakeSender = std::make_unique<FakeNotificationSender>();
            sender = fakeSender.get();
            notifier = std::make_unique<Notifier>(&playback, &session, &annotations, &settings, &window, std::move(fakeSender));
            notifier->setClock([this]() {
                return now;
            });
        }

        PlaybackController *controller()
        {
            return playback.controller();
        }

        Session session;
        Playback playback;
        Search search;
        Annotations annotations;
        AppSettings settings;
        FakeWindowState window;
        FakeNotificationSender *sender = nullptr;
        std::unique_ptr<Notifier> notifier;
        qint64 now = 0;
    };

    static Song song(int index, const QString &coverArtId = QString())
    {
        Song result;
        result.id = QStringLiteral("s0-0-%1").arg(index);
        result.title = QStringLiteral("Title %1").arg(index);
        result.artistName = QStringLiteral("Artist %1").arg(index);
        result.albumName = QStringLiteral("Album %1").arg(index);
        result.coverArtId = coverArtId;
        return result;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_audio.isValid());
        const QString path = m_audio.filePath(QStringLiteral("click.wav"));
        QVERIFY(writeClickTrack(path, 30));
        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        m_wav = file.readAll();
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_credentials.passwords.clear();
    }

    void settingIsOnByDefaultAndIsStored()
    {
        const QString file = m_config.filePath(QStringLiteral("setting"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(settings.notifyOnSongChange());
            settings.setNotifyOnSongChange(false);
        }
        AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
        QVERIFY(!settings.notifyOnSongChange());
    }

    void aSongChangeWithAnInactiveWindowSendsOneNotification()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.controller()->playSongs({song(1)});
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->calls.size(), 1, waitMs);
        const auto call = f.sender->calls.first();
        QCOMPARE(call.kind, Kind::Song);
        QCOMPARE(call.title, QStringLiteral("Title 1"));
        QCOMPARE(call.text, QStringLiteral("Artist 1 - Album 1"));
        QVERIFY(!call.cover.isNull()); // The song has no cover art id, so the cover of the song id comes (the server accepts a song id).
    }

    void aSongWithOnlyOnePartOfTheDetailsShowsThatPart()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        Song noAlbum = song(1);
        noAlbum.albumName.clear();
        f.controller()->playSongs({noAlbum});
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->calls.size(), 1, waitMs);
        QCOMPARE(f.sender->calls.first().text, QStringLiteral("Artist 1"));
    }

    void theCoverComesFromTheCache()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.controller()->playSongs({song(1, QStringLiteral("al-1"))});
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->calls.size(), 1, waitMs);
        QVERIFY(!f.sender->calls.first().cover.isNull());
    }

    void aCoverThatFailsStillSendsTheNotification()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.controller()->playSongs({song(1, QStringLiteral("none-1"))});
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->calls.size(), 1, waitMs);
        QVERIFY(f.sender->calls.first().cover.isNull());
    }

    void anActiveWindowGetsNoNotification()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.window.active = true;
        f.controller()->playSongs({song(1), song(2)});
        QTRY_VERIFY_WITH_TIMEOUT(f.controller()->isPlaying(), waitMs);
        f.controller()->next();
        QCOMPARE(f.controller()->currentSongVariant().value<Song>().id, song(2).id);
        QTest::qWait(200);
        QVERIFY(f.sender->calls.isEmpty());
    }

    void theRestoreOfTheQueueAndItsPlaySendNothing()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.controller()->restore({song(1), song(2)}, 1, 0);
        QTest::qWait(200);
        QVERIFY(f.sender->calls.isEmpty());

        // The play of the restored song is not news.
        f.controller()->play();
        QTRY_VERIFY_WITH_TIMEOUT(f.controller()->isPlaying(), waitMs);
        QTest::qWait(200);
        QVERIFY(f.sender->calls.isEmpty());
    }

    void theSameSongAgainSendsNothing()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.controller()->playSongs({song(1), song(2)});
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->calls.size(), 1, waitMs);

        f.controller()->pause();
        f.controller()->play();
        f.controller()->stop();
        f.controller()->play();
        f.controller()->playIndex(0);
        QTest::qWait(300);
        QCOMPARE(f.sender->calls.size(), 1);

        f.controller()->next();
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->calls.size(), 2, waitMs);
        QCOMPARE(f.sender->calls.last().title, QStringLiteral("Title 2"));
    }

    void aStepWhilePausedSendsNothing()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.controller()->playSongs({song(1), song(2)});
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->calls.size(), 1, waitMs);
        f.controller()->pause();
        f.controller()->next();
        QTest::qWait(300);
        QCOMPARE(f.sender->calls.size(), 1);
    }

    void aQuickSecondChangeSendsTheNewSongOfTheSameKind()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.controller()->playSongs({song(1), song(2)});
        f.controller()->next();
        QTRY_VERIFY_WITH_TIMEOUT(f.sender->count(Kind::Song) >= 1, waitMs);
        QTest::qWait(300);
        // The sender replaces a notification of the same kind. So the last call holds the new song, and every call is a song.
        QCOMPARE(f.sender->calls.size(), f.sender->count(Kind::Song));
        QCOMPARE(f.sender->calls.last().title, QStringLiteral("Title 2"));
    }

    void withTheSettingOffSongsSendNothingAndErrorsStillSend()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.settings.setNotifyOnSongChange(false);
        f.controller()->playSongs({song(1), song(2)});
        QTRY_VERIFY_WITH_TIMEOUT(f.controller()->isPlaying(), waitMs);
        f.controller()->next();
        QTest::qWait(300);
        QVERIFY(f.sender->calls.isEmpty());

        server.failingEndpoint = QStringLiteral("star");
        f.annotations.setStarred(QVariant::fromValue(song(2)), true);
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->count(Kind::Error), 1, waitMs);
    }

    void anErrorSendsAlsoWhenTheWindowIsActive()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.window.active = true;
        server.failingEndpoint = QStringLiteral("star");
        f.annotations.setStarred(QVariant::fromValue(song(1)), true);
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->count(Kind::Error), 1, waitMs);
        const auto call = f.sender->calls.first();
        QVERIFY(!call.title.isEmpty());
        QVERIFY(call.text.contains(QStringLiteral("Title 1")));
    }

    void aSongThatCannotLoadSendsAnError()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.window.active = true;
        server.streamData.clear(); // The server answers the stream with an error document.
        f.controller()->playSongs({song(1)});
        QTRY_VERIFY_WITH_TIMEOUT(f.sender->count(Kind::Error) >= 1, waitMs);
        QVERIFY(f.sender->calls.first().text.contains(QStringLiteral("cannot be played")));
    }

    void aServerThatDoesNotAnswerSendsAnError()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        server.offline = true;
        f.session.refresh(true);
        QTRY_VERIFY_WITH_TIMEOUT(f.sender->count(Kind::Error) >= 1, 30'000);
        QVERIFY(!f.sender->calls.first().text.isEmpty());
    }

    void theSameErrorSendsOnceInThirtySeconds()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        server.failingEndpoint = QStringLiteral("star");
        const auto fail = [&f]() {
            f.annotations.dismissError();
            f.annotations.setStarred(QVariant::fromValue(song(1)), true);
            QTRY_VERIFY_WITH_TIMEOUT(!f.annotations.errorMessage().isEmpty(), waitMs);
            QTest::qWait(50);
        };
        fail();
        QCOMPARE(f.sender->count(Kind::Error), 1);

        f.now = Notifier::kErrorIntervalMs - 1;
        fail();
        QCOMPARE(f.sender->count(Kind::Error), 1);

        f.now = Notifier::kErrorIntervalMs;
        fail();
        QCOMPARE(f.sender->count(Kind::Error), 2);
    }
};

QTEST_MAIN(TestNotifier)
#include "tst_notifier.moc"
