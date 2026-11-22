// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// A device of the C++ group code, as the peer of a Rust device in a group test. The Rust objects have one core in the process, so the test
// has one Rust device. The other devices are C++ objects: a session for the fake server, and the C++ Playback with its group. The cross
// tests of the group prove that the C++ and the Rust group code interoperate. The C++ group classes go with S32.
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "testing/silentmp3.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <QTemporaryDir>
#include <QTest>

namespace Araeplay::Testing
{
/// The songs of the fake server are a silent MP3. The player of the C++ peer opens it. A song that is not a file of audio makes the
/// player of the peer fail, and a failed load of libmpv has damaged the heap of the process in these tests.
inline void serveAudio(FakeNavidrome &server)
{
    server.streamData = silentMp3(120);
}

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
} // namespace Araeplay::Testing
