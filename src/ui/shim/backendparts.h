// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The make of an ApiError for the Rust signals. Rust cannot build the C++ struct itself.
#include <memory>

#include <QString>

#include "ui/shim/apierror.h"

// The make of the parts of the Rust object Backend. cxx-qt cannot make a QObject from Rust, so Rust calls these three functions.
// The header only declares them. The classes come from the header that cxx-qt writes (see backendparts.cpp).
namespace Flutterplay
{
class Backend;
namespace Rust
{
class LibraryService;
class OfflineMode;
class WriteQueue;
} // namespace Rust

namespace Shim
{
Rust::LibraryService *makeLibraryService(Backend *parent);
Rust::OfflineMode *makeOfflineMode(Backend *parent);
Rust::WriteQueue *makeWriteQueue(Backend *parent);

/// The error with the kind (a value of ApiError::Kind), the English detail and the code.
std::unique_ptr<ApiError> makeApiError(int kind, const QString &detail, int code);

/// Process queued events on the Qt application thread when a QCoreApplication is running on this thread.
void flushQueuedEvents();
} // namespace Shim
} // namespace Flutterplay
