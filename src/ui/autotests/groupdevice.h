// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// A second device in the same process for group tests. In C++ mode it is a C++ Session + Playback; in Rust mode it is a second
// independent araeplay_core::Core (Testing::TestGroupPeer).

#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "testing/silentmp3.h"

#if !ARAEPLAY_UI_RUST
#include "testing/fakediscovery.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"
#else
#include "araeplay_desktop/src/testing.cxx.h"
#include "ui/shim/groupdata.h"
#include "ui/shim/groupmode.h"
#include "ui/shim/recordsdata.h"
#endif

#include <QTemporaryDir>
#include <QTest>
#include <QVariantMap>

#include <string>

namespace Araeplay::Testing
{
/// The songs of the fake server are a silent MP3. The player of the peer opens it. A song that is not a file of audio makes the
/// player of the peer fail, and a failed load of libmpv has damaged the heap of the process in these tests.
inline void serveAudio(FakeNavidrome &server)
{
    server.streamData = silentMp3(120);
}

#if !ARAEPLAY_UI_RUST
struct CppDevice {
    CppDevice(FakeNavidrome &server, MemoryCredentialStore &credentials)
        : session(data.path(), cache.path(), &credentials)
        , playback(&session)
    {
        playback.setGroupDiscovery(&publisher, &browserBackend);
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!playback.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        playback.setRestoreQueue(false);
        session.start();
        session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        session.confirmPlainHttp();
    }

    /// Wait until the session is ready and the library is read.
    bool waitReady(int timeoutMs = 30'000)
    {
        return QTest::qWaitFor([this] { return session.state() == Session::Ready && !session.isSyncing(); }, timeoutMs);
    }

    GroupPlayback *group() const
    {
        return playback.group();
    }

    QTemporaryDir data;
    QTemporaryDir cache;
    FakePublisher publisher;
    FakeBrowserBackend browserBackend;
    Session session;
    Playback playback;
};
#else
struct CppDevice {
    struct MemberInfo {
        quint32 memberId = 0;
        QString name;
    };

    struct CountOnlyList {
        int count = 0;
        int size() const { return count; }
    };

    struct GroupStateSnapshot {
        QList<MemberInfo> members;
        CountOnlyList queue;
        CountOnlyList suggestions;
    };

    class QueueProxy
    {
    public:
        explicit QueueProxy(const TestGroupPeer &peer)
            : m_peer(peer)
        {
        }

        int rowCount() const
        {
            return static_cast<int>(m_peer.queue_count());
        }

        quint64 itemIdAt(int row) const
        {
            if (row < 0) {
                return 0;
            }
            return static_cast<quint64>(m_peer.queue_item_id_at(static_cast<std::size_t>(row)));
        }

    private:
        const TestGroupPeer &m_peer;
    };

    class GroupProxy
    {
    public:
        explicit GroupProxy(TestGroupPeer &peer)
            : m_peer(peer)
            , m_queue(peer)
        {
        }

        bool host(const QString &groupName, const QString &displayName, GroupMode mode, quint16 port = 0)
        {
            const std::string g = groupName.toStdString();
            const std::string d = displayName.toStdString();
            return m_peer.host(::rust::Str(g), ::rust::Str(d), static_cast<std::int32_t>(mode), port);
        }

        void join(const QString &address, quint16 port, const QString &key, const QString &name)
        {
            const std::string a = address.toStdString();
            const std::string k = key.toStdString();
            const std::string n = name.toStdString();
            m_peer.join(::rust::Str(a), port, ::rust::Str(k), ::rust::Str(n));
        }

        void leave()
        {
            m_peer.leave();
        }

        void kick(quint32 memberId)
        {
            m_peer.kick(memberId);
        }

        void setMode(GroupMode mode)
        {
            m_peer.set_mode(static_cast<std::int32_t>(mode));
        }

        void add(const Song &song)
        {
            const std::string id = song.id.toStdString();
            const std::string title = song.title.toStdString();
            const std::string artist = song.artistName.toStdString();
            const std::string album = song.albumName.toStdString();
            const std::string cover = song.coverArtId.toStdString();
            m_peer.add_song(::rust::Str(id), ::rust::Str(title), ::rust::Str(artist), ::rust::Str(album), ::rust::Str(cover), song.durationMs);
        }

        void suggest(const Song &song)
        {
            const std::string id = song.id.toStdString();
            const std::string title = song.title.toStdString();
            const std::string artist = song.artistName.toStdString();
            const std::string album = song.albumName.toStdString();
            m_peer.suggest_song(::rust::Str(id), ::rust::Str(title), ::rust::Str(artist), ::rust::Str(album), song.durationMs);
        }

        void playItem(quint64 itemId)
        {
            m_peer.play_item(itemId);
        }

        bool inGroup() const
        {
            return m_peer.in_group();
        }

        quint16 port() const
        {
            return m_peer.port();
        }

        QString joinKey() const
        {
            const auto key = m_peer.join_key();
            return QString::fromUtf8(key.data(), static_cast<qsizetype>(key.size()));
        }

        QString groupName() const
        {
            const auto name = m_peer.group_name();
            return QString::fromUtf8(name.data(), static_cast<qsizetype>(name.size()));
        }

        GroupMode mode() const
        {
            return static_cast<GroupMode>(m_peer.mode());
        }

        int memberCount() const
        {
            return static_cast<int>(m_peer.member_count());
        }

        int suggestionCount() const
        {
            return static_cast<int>(m_peer.suggestion_count());
        }

        QueueProxy *queue()
        {
            return &m_queue;
        }

        GroupStateSnapshot state() const
        {
            GroupStateSnapshot snap;
            const std::size_t members = m_peer.member_count();
            for (std::size_t i = 0; i < members; ++i) {
                const auto name = m_peer.member_name_at(i);
                snap.members.append({m_peer.member_id_at(i), QString::fromUtf8(name.data(), static_cast<qsizetype>(name.size()))});
            }
            snap.queue.count = static_cast<int>(m_peer.queue_count());
            snap.suggestions.count = static_cast<int>(m_peer.suggestion_count());
            return snap;
        }

        QList<GroupGuest::Error> takeEndedErrors()
        {
            QList<GroupGuest::Error> out;
            for (const std::int32_t code : m_peer.take_ended_errors()) {
                out.append(static_cast<GroupGuest::Error>(code));
            }
            return out;
        }

        QStringList takeRotatedKeys()
        {
            QStringList out;
            for (const auto &key : m_peer.take_rotated_keys()) {
                out.append(QString::fromUtf8(key.data(), static_cast<qsizetype>(key.size())));
            }
            return out;
        }

    private:
        TestGroupPeer &m_peer;
        QueueProxy m_queue;
    };

    class ControllerQueueProxy
    {
    public:
        explicit ControllerQueueProxy(const TestGroupPeer &peer)
            : m_peer(peer)
        {
        }

        Song currentSong() const
        {
            Song s;
            const auto id = m_peer.current_song_id();
            const auto title = m_peer.current_song_title();
            const auto artist = m_peer.current_song_artist();
            const auto album = m_peer.current_song_album();
            s.id = QString::fromUtf8(id.data(), static_cast<qsizetype>(id.size()));
            s.title = QString::fromUtf8(title.data(), static_cast<qsizetype>(title.size()));
            s.artistName = QString::fromUtf8(artist.data(), static_cast<qsizetype>(artist.size()));
            s.albumName = QString::fromUtf8(album.data(), static_cast<qsizetype>(album.size()));
            return s;
        }

    private:
        const TestGroupPeer &m_peer;
    };

    class ControllerProxy
    {
    public:
        explicit ControllerProxy(const TestGroupPeer &peer)
            : m_queue(peer)
        {
        }

        ControllerQueueProxy *queue()
        {
            return &m_queue;
        }

    private:
        ControllerQueueProxy m_queue;
    };

    class PlaybackProxy
    {
    public:
        explicit PlaybackProxy(TestGroupPeer &peer)
            : m_peer(peer)
            , m_controller(peer)
        {
        }

        void play(const QVariantMap &list, int row = 0)
        {
            const std::string albumId = list.value(QStringLiteral("albumId")).toString().toStdString();
            m_peer.play_album(::rust::Str(albumId), static_cast<std::size_t>(std::max(0, row)));
        }

        ControllerProxy *controller()
        {
            return &m_controller;
        }

    private:
        TestGroupPeer &m_peer;
        ControllerProxy m_controller;
    };

    CppDevice(FakeNavidrome &server, MemoryCredentialStore &credentials)
        : m_peer(new_test_group_peer(::rust::Str(data.path().toStdString()), ::rust::Str(cache.path().toStdString())))
        , m_group(*m_peer)
        , playback(*m_peer)
    {
        Q_UNUSED(credentials);
        const std::string url = server.url().toString().toStdString();
        const std::string user = server.user.toStdString();
        const std::string pass = server.password.toStdString();
        m_peer->connect_to_server(::rust::Str(url), ::rust::Str(user), ::rust::Str(pass));
    }

    bool waitReady(int timeoutMs = 30'000)
    {
        return QTest::qWaitFor([this] { return m_peer->is_ready(); }, timeoutMs);
    }

    GroupProxy *group()
    {
        return &m_group;
    }

    QTemporaryDir data;
    QTemporaryDir cache;
    ::rust::Box<TestGroupPeer> m_peer;
    GroupProxy m_group;
    PlaybackProxy playback;
};
#endif
} // namespace Araeplay::Testing
