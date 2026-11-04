// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/library/librarystore.h"

#include <QObject>
#include <QThread>

#include <functional>
#include <memory>

namespace Araeplay
{
/// Runs the library cache on a worker thread, so that the main thread never waits for the database.
///
/// Every database call is a job. The job runs on the worker thread in the order of the calls.
/// The result goes back to the thread of the context object. The result does not arrive when the
/// context object is deleted before the job ends.
class LibraryService : public QObject
{
    Q_OBJECT

public:
    explicit LibraryService(QObject *parent = nullptr);
    ~LibraryService() override;

    /// Open the database file on the worker thread. The callback gets an empty text on success, or the error text.
    void open(const QString &path, QObject *context, std::function<void(QString)> done);

    /// Run a job on the worker thread and give its result to the callback.
    template<typename R>
    void run(std::function<R(LibraryStore &)> job, QObject *context, std::function<void(R)> done)
    {
        submit([job = std::move(job), context, done = std::move(done)](LibraryStore &store) {
            R result = job(store);
            QMetaObject::invokeMethod(
                context,
                [done, result = std::move(result)]() mutable {
                    done(std::move(result));
                },
                Qt::QueuedConnection);
        });
    }

    /// Tell the models that the cache has changed. The models read their lists again.
    void notifyChanged();

Q_SIGNALS:
    void libraryChanged();

private:
    class Worker;
    void submit(std::function<void(LibraryStore &)> job);

    QThread m_thread;
    Worker *m_worker;
};
} // namespace Araeplay
