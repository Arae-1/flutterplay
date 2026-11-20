// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.araeplay.spike

Item {
    id: root

    width: 120
    height: 80

    readonly property int singletonValue: SpikeSingleton.value
    readonly property bool running: SpikeSingleton.state === SpikeSingleton.Running
    readonly property int runningValue: SpikeSingleton.Running
    readonly property int hostControl: SpikeMode.HostControl
    readonly property string label: SpikeTexts.label(3)
    readonly property int coverStatus: cover.status
    readonly property alias rows: rowModel
    readonly property alias item: spikeItem

    function bump(by: int): int {
        return SpikeSingleton.bump(by);
    }

    SpikeRows {
        id: rowModel
    }

    SpikeItem {
        id: spikeItem

        anchors.fill: parent
        level: 0.5
    }

    Image {
        id: cover

        width: 4
        height: 4
        source: "image://spike/abc"
    }
}
