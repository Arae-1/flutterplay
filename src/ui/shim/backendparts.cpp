// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/backendparts.h"

#include "flutterplay_desktop/src/backend.cxxqt.h"

#include <QCoreApplication>
#include <QEventLoop>
#include <QThread>

// A cxx-qt object with Initialize has no constructor with a parent, so the parent is set after the make.
namespace Flutterplay::Shim
{
Rust::LibraryService *makeLibraryService(Backend *parent)
{
    auto *part = new Rust::LibraryService();
    part->setParent(parent);
    return part;
}

Rust::OfflineMode *makeOfflineMode(Backend *parent)
{
    auto *part = new Rust::OfflineMode();
    part->setParent(parent);
    return part;
}

Rust::WriteQueue *makeWriteQueue(Backend *parent)
{
    auto *part = new Rust::WriteQueue();
    part->setParent(parent);
    return part;
}

std::unique_ptr<ApiError> makeApiError(int kind, const QString &detail, int code)
{
    auto error = std::make_unique<ApiError>();
    error->kind = static_cast<ApiError::Kind>(kind);
    error->detail = detail;
    error->code = code;
    return error;
}

void flushQueuedEvents()
{
    if (auto *app = QCoreApplication::instance(); app && QThread::currentThread() == app->thread()) {
        QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents);
    }
}
} // namespace Flutterplay::Shim
