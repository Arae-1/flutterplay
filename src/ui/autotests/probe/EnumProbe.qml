// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.flutterplay.probe

Item {
    id: root

    readonly property alias alpha: alphaObject
    readonly property alias beta: betaObject
    readonly property alias rows: rowsObject

    // The bare name "State" of two objects, with other keys.
    readonly property int alphaDone: ProbeAlpha.State.Done
    readonly property int betaDone: ProbeBeta.State.Done
    readonly property int betaFailed: ProbeBeta.State.Failed
    // The access without the name of the enum.
    readonly property int alphaBusy: ProbeAlpha.Busy
    readonly property int betaRunning: ProbeBeta.Running
    // The state of an object compared with the value of its enum.
    readonly property bool alphaIsBusy: alphaObject.state === ProbeAlpha.State.Busy
    readonly property bool betaIsFailed: betaObject.state === ProbeBeta.State.Failed
    // The enum that the Rust object itself has.
    readonly property int alphaOwn: ProbeAlpha.ProbeAlphaState.Busy

    ProbeAlpha {
        id: alphaObject
    }

    ProbeBeta {
        id: betaObject
    }

    ProbeRows {
        id: rowsObject
    }
}
