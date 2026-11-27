// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The make of the Rust object VisualiserController with its settings file. cxx-qt makes the object without a file, so this function
// attaches the file. The function is inline and uses the class of the crate, so only the C++ code of the application and of the tests
// includes this header (the crate flutterplay_desktop does not).

#include "flutterplay_desktop/src/visualiser.cxxqt.h"
#include "ui/shim/visualiserstore.h"

#include <KSharedConfig>

#include <QObject>

#include <utility>

namespace Flutterplay::Shim
{
/// Make the visualiser of the settings file of `config`. The object is the child of `parent` and owns its file.
inline Rust::VisualiserController *makeVisualiserController(KSharedConfig::Ptr config, QObject *parent)
{
    auto *visualiser = new Rust::VisualiserController;
    visualiser->setParent(parent);
    // The file lives as long as the object does. The object only holds the pointer for its calls.
    auto *file = new VisualiserFile(std::move(config));
    QObject::connect(visualiser, &QObject::destroyed, [file]() {
        delete file;
    });
    visualiser->attach(file);
    return visualiser;
}
} // namespace Flutterplay::Shim
