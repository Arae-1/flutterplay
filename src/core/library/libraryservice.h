// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/library/librarystore.h"
#include "core/library/listeningstatsstore.h"

#include <QObject>
#include <QPointer>
#include <QThread>

#include <functional>
#include <memory>

namespace Araeplay
{
/// Runs the library cache on a worker thread, so that the main thread never waits for the database.
///
/// Every database call is a job. The job runs on the worker thread in the order of the calls.
/// The result goes back to the thread of the service. The context object shall live in that thread.
/// The result does not arrive when the context object is deleted before the job ends.
///
/// The worker thread never uses the context pointer. It posts the result to the service, and the
/// service checks a guarded pointer in its own thread. So the check cannot race with the deletion.
class LibraryService : public QObject
{
    Q_OBJECT

public:
    explicit LibraryService(QObject *parent = nullptr);
    ~LibraryService() override;

    /// Open the database file on the worker thread. The callback gets an empty text on success, or the error text.
    void open(const QString &path, QObject *context, std::function<void(QString)> done);

    /// The path of the database file that open() was called with. Empty before open(). Another connection may read the file (WAL mode).
    QString databasePath() const
    {
        return m_databasePath;
    }

    /// Run a job on the worker thread and give its result to the callback.
    template<typename R>
    void run(std::function<R(LibraryStore &)> job, QObject *context, std::function<void(R)> done)
    {
        Q_ASSERT(context && context->thread() == thread());
        submit([this, job = std::move(job), context = QPointer<QObject>(context), done = std::move(done)](LibraryStore &store) {
            R result = job(store);
            deliver(context, [done, result = std::move(result)]() mutable {
                done(std::move(result));
            });
        });
    }

    /// Tell the models that the cache has changed. The models read their lists again.
    void notifyChanged();

    /// Read listening statistics on the worker thread and deliver the report to the context thread.
    void listeningStats(qint64 sinceMs, qint64 nowMs, int limit, QObject *context, std::function<void(ListeningStatsReport)> done);

Q_SIGNALS:
    void libraryChanged();

private:
    class Worker;
    void submit(std::function<void(LibraryStore &)> job);
    /// Called on the worker thread. Runs "call" in the thread of the service, only when the context still exists.
    void deliver(QPointer<QObject> context, std::function<void()> call);

    QThread m_thread;
    Worker *m_worker;
    QString m_databasePath;
};
} // namespace Araeplay
