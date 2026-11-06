// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/libraryservice.h"

#include <QEventLoop>
#include <QSemaphore>
#include <QThread>
#include <QTest>

#include <memory>
#include <thread>

using namespace Araeplay;

namespace
{
/// Open the database in memory and wait until it is open.
void openInMemory(LibraryService &service, QObject *context)
{
    bool opened = false;
    service.open(QStringLiteral(":memory:"), context, [&opened](QString error) {
        opened = error.isEmpty();
    });
    QTRY_VERIFY2_WITH_TIMEOUT(opened, "The database did not open.", 10'000);
}
} // namespace

class TestLibraryService : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void resultGoesToTheCallback()
    {
        LibraryService service;
        openInMemory(service, &service);
        int result = 0;
        service.run<int>(
            [](LibraryStore &) {
                return 7;
            },
            &service,
            [&result](int value) {
                result = value;
            });
        QTRY_COMPARE_WITH_TIMEOUT(result, 7, 10'000);
    }

    void contextThatEndsBeforeTheAnswerGetsNoCall()
    {
        LibraryService service;
        openInMemory(service, &service);
        QSemaphore started;
        QSemaphore gate;
        auto context = std::make_unique<QObject>();
        bool called = false;
        service.run<int>(
            [&started, &gate](LibraryStore &) {
                started.release();
                gate.acquire();
                return 1;
            },
            context.get(),
            [&called](int) {
                called = true;
            });
        // The job runs. Delete the context while the job is in flight, then let the job end.
        QVERIFY(started.tryAcquire(1, 10'000));
        context.reset();
        gate.release();

        // A second job answers after the first job. When its answer has arrived, the answer of the first job was due.
        bool second = false;
        service.run<int>(
            [](LibraryStore &) {
                return 2;
            },
            &service,
            [&second](int) {
                second = true;
            });
        QTRY_VERIFY_WITH_TIMEOUT(second, 10'000);
        QVERIFY(!called);
    }

    void contextThatEndsBeforeTheDatabaseOpensGetsNoCall()
    {
        LibraryService service;
        QSemaphore started;
        QSemaphore gate;
        // Hold the worker thread, so that the open call waits in the queue.
        service.run<int>(
            [&started, &gate](LibraryStore &) {
                started.release();
                gate.acquire();
                return 0;
            },
            &service,
            [](int) {});
        auto context = std::make_unique<QObject>();
        bool called = false;
        service.open(QStringLiteral(":memory:"), context.get(), [&called](QString) {
            called = true;
        });
        context.reset();
        gate.release();
        openInMemory(service, &service);
        QVERIFY(!called);
    }

    void serviceThatEndsWithAJobInFlightEndsSafely()
    {
        QSemaphore started;
        QSemaphore gate;
        bool called = false;
        auto service = std::make_unique<LibraryService>();
        openInMemory(*service, service.get());
        service->run<int>(
            [&started, &gate](LibraryStore &) {
                started.release();
                gate.acquire();
                return 1;
            },
            service.get(),
            [&called](int) {
                called = true;
            });
        // Queue more jobs behind the job in flight.
        for (int i = 0; i < 20; ++i) {
            service->run<int>(
                [](LibraryStore &) {
                    return 0;
                },
                service.get(),
                [&called](int) {
                    called = true;
                });
        }
        QVERIFY(started.tryAcquire(1, 10'000));
        // The delete waits for the worker thread. This thread lets the job end after the delete has started.
        std::thread releaser([&gate]() {
            QThread::msleep(50);
            gate.release();
        });
        service.reset();
        releaser.join();
        // No answer arrives after the service has ended.
        QCoreApplication::processEvents();
        QVERIFY(!called);
    }
};

QTEST_MAIN(TestLibraryService)
#include "tst_libraryservice.moc"
