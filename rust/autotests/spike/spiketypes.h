// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The registration of the spike types of slice S1. The method is the method of src/ui/qmltypes.h (RUST_PLAN.md, section 31):
// a plain cxx-qt bridge, and QML_FOREIGN here.
#include "araeplay_desktop/src/spike.cxxqt.h"

#include <QJSEngine>
#include <QQmlEngine>
#include <QtQml/qqmlregistration.h>

/// Question 1: a singleton that the application makes, with a C++ create().
struct SpikeSingletonForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::SpikeSingleton)
    QML_NAMED_ELEMENT(SpikeSingleton)
    QML_SINGLETON

public:
    inline static Araeplay::SpikeSingleton *instance = nullptr;

    static Araeplay::SpikeSingleton *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// Question 6: a singleton that the engine makes (no create()).
struct SpikeTextsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::SpikeTexts)
    QML_NAMED_ELEMENT(SpikeTexts)
    QML_SINGLETON
};

/// Question 6: a type that QML never makes. It gives QML the values of the enum.
struct SpikeModeForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::SpikeMode)
    QML_NAMED_ELEMENT(SpikeMode)
    QML_UNCREATABLE("The mode has only values.")
};

/// Question 2: a model that QML makes.
struct SpikeRowsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::SpikeRows)
    QML_NAMED_ELEMENT(SpikeRows)
};

/// Question 3: an item that QML makes.
struct SpikeItemForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::SpikeItem)
    QML_NAMED_ELEMENT(SpikeItem)
};
