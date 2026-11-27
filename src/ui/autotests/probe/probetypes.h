// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The registration of the probe objects of tst_rustprobe, and the shims for the enum names. The method is the method of src/ui/qmltypes.h:
// a plain cxx-qt bridge, and QML_FOREIGN here.
//
// THE PATTERN FOR ENUMS (see rust/crates/flutterplay-desktop/src/qt_support/mod.rs for the Rust side):
//  - A Rust "qenum" makes a C++ alias with the name of the enum in the GLOBAL namespace. So the name must be unique in all of C++.
//    The rule: the name of the Rust enum is the name of the object and the name of the C++ enum: ProbeAlphaState for "State" of ProbeAlpha.
//  - QML shall still see the bare name "State" (ProbeAlpha.State.Done). A small shim class holds the enum with the bare name, and the
//    foreign type registers it with QML_EXTENDED. The static_asserts below tie the values of the shim to the values of the Rust enum.
#include "flutterplay_desktop/src/probe.cxxqt.h"

#include <QQmlEngine>
#include <QtQml/qqmlregistration.h>

namespace Flutterplay
{
/// The enums of ProbeAlpha as QML sees them.
class ProbeAlphaEnums : public QObject
{
    Q_OBJECT

public:
    enum State {
        Idle,
        Busy,
        Done,
    };
    Q_ENUM(State)

    explicit ProbeAlphaEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

/// The enums of ProbeBeta as QML sees them. Another object with an enum "State", and other keys.
class ProbeBetaEnums : public QObject
{
    Q_OBJECT

public:
    enum State {
        Idle,
        Running,
        Failed,
        Done,
    };
    Q_ENUM(State)

    explicit ProbeBetaEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

static_assert(int(ProbeAlphaEnums::Idle) == int(ProbeAlpha::ProbeAlphaState::Idle));
static_assert(int(ProbeAlphaEnums::Busy) == int(ProbeAlpha::ProbeAlphaState::Busy));
static_assert(int(ProbeAlphaEnums::Done) == int(ProbeAlpha::ProbeAlphaState::Done));
static_assert(int(ProbeBetaEnums::Idle) == int(ProbeBeta::ProbeBetaState::Idle));
static_assert(int(ProbeBetaEnums::Running) == int(ProbeBeta::ProbeBetaState::Running));
static_assert(int(ProbeBetaEnums::Failed) == int(ProbeBeta::ProbeBetaState::Failed));
static_assert(int(ProbeBetaEnums::Done) == int(ProbeBeta::ProbeBetaState::Done));
} // namespace Flutterplay

struct ProbeAlphaForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::ProbeAlpha)
    QML_NAMED_ELEMENT(ProbeAlpha)
    QML_EXTENDED(Flutterplay::ProbeAlphaEnums)
};

struct ProbeBetaForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::ProbeBeta)
    QML_NAMED_ELEMENT(ProbeBeta)
    QML_EXTENDED(Flutterplay::ProbeBetaEnums)
};

struct ProbeRowsForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::ProbeRows)
    QML_NAMED_ELEMENT(ProbeRows)
};
