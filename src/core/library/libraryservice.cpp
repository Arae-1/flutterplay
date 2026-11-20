// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/libraryservice.h"

namespace Araeplay
{
/// Lives on the worker thread. Owns the store, because the database connection belongs to one thread.
class LibraryService::Worker : public QObject
{
public:
    std::unique_ptr<LibraryStore> store;
};

LibraryService::LibraryService(QObject *parent)
    : QObject(parent)
    , m_worker(new Worker)
{
    m_worker->moveToThread(&m_thread);
    m_thread.setObjectName(QStringLiteral("araeplay-library"));
    m_thread.start();
}

LibraryService::~LibraryService()
{
    // Close the database on the worker thread, then stop the thread.
    QMetaObject::invokeMethod(
        m_worker,
        [worker = m_worker]() {
            worker->store.reset();
        },
        Qt::BlockingQueuedConnection);
    m_thread.quit();
    m_thread.wait();
    delete m_worker;
}

void LibraryService::submit(std::function<void(LibraryStore &)> job)
{
    QMetaObject::invokeMethod(
        m_worker,
        [worker = m_worker, job = std::move(job)]() {
            if (worker->store) {
                job(*worker->store);
            }
        },
        Qt::QueuedConnection);
}

void LibraryService::deliver(QPointer<QObject> context, std::function<void()> call)
{
    // The service ends only after the worker thread has ended, so "this" is valid here.
    // The event goes away with the service. The check of the pointer runs in the thread of the service.
    QMetaObject::invokeMethod(
        this,
        [context, call = std::move(call)]() {
            if (context) {
                call();
            }
        },
        Qt::QueuedConnection);
}

void LibraryService::open(const QString &path, QObject *context, std::function<void(QString)> done)
{
    Q_ASSERT(context && context->thread() == thread());
    m_databasePath = path;
    QMetaObject::invokeMethod(
        m_worker,
        [this, worker = m_worker, path, context = QPointer<QObject>(context), done = std::move(done)]() {
            auto store = std::make_unique<LibraryStore>();
            QString error;
            if (store->open(path)) {
                worker->store = std::move(store);
            } else {
                error = store->lastError().isEmpty() ? QStringLiteral("Unknown storage error") : store->lastError();
            }
            deliver(context, [done, error]() {
                done(error);
            });
        },
        Qt::QueuedConnection);
}

void LibraryService::notifyChanged()
{
    Q_EMIT libraryChanged();
}

void LibraryService::listeningStats(qint64 sinceMs, qint64 nowMs, int limit, QObject *context, std::function<void(ListeningStatsReport)> done)
{
    run<ListeningStatsReport>(
        [sinceMs, nowMs, limit](LibraryStore &store) {
            return ListeningStatsStore(store).report(sinceMs, nowMs, limit);
        },
        context,
        std::move(done));
}
} // namespace Araeplay
