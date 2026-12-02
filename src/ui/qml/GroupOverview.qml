// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The content of the module "Group": the group name, the mode, the members, and the settings of this device.
Item {
    id: root

    readonly property var group: Player.group
    readonly property bool hosting: group.role === GroupPlayback.Host

    Kirigami.PlaceholderMessage {
        objectName: "groupOverviewEmpty"
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 2
        visible: !root.group.inGroup
        icon.name: "system-users"
        text: i18nc("@info:placeholder", "You are not in a group")
        helpfulAction: Kirigami.Action {
            icon.name: "system-users"
            text: i18nc("@action:button", "Open Listen together")
            onTriggered: applicationWindow().openPage("GroupPage")
        }
    }

    ColumnLayout {
        objectName: "groupOverview"
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.largeSpacing
        visible: root.group.inGroup

        Kirigami.Heading {
            level: 3
            Layout.fillWidth: true
            text: root.group.groupName
            elide: Text.ElideRight
        }
        QQC2.Label {
            Layout.fillWidth: true
            text: GroupText.mode(root.group.mode)
            wrapMode: Text.Wrap
            opacity: 0.7
        }
        QQC2.Label {
            objectName: "overviewAddressLabel"
            Layout.fillWidth: true
            visible: root.group.displayAddress !== ""
            text: root.group.displayAddress
            font.family: Kirigami.Theme.fixedWidthFont.family
            elide: Text.ElideRight
            opacity: 0.7
        }
        QQC2.Label {
            Layout.fillWidth: true
            text: i18ncp("@info", "%1 member", "%1 members", root.group.memberCount)
            font.bold: true
        }
        Repeater {
            model: root.group.members

            delegate: QQC2.Label {
                required property string name
                required property bool isHost
                required property bool isSelf

                Layout.fillWidth: true
                elide: Text.ElideRight
                text: isHost ? i18nc("@info member name, the member is the host", "%1 (host)", name) : isSelf ? i18nc("@info member name, you are this member", "%1 (you)", name) : name
            }
        }

        Kirigami.Separator {
            Layout.fillWidth: true
        }
        QQC2.Switch {
            objectName: "overviewMuteSwitch"
            text: i18nc("@option:check", "Mute this device")
            checked: root.group.mute
            onToggled: root.group.mute = checked
        }
        RowLayout {
            Layout.fillWidth: true
            visible: !root.hosting
            spacing: Kirigami.Units.largeSpacing

            QQC2.Label {
                Layout.fillWidth: true
                text: i18nc("@label", "Audio offset:")
                elide: Text.ElideRight
            }
            LatencyOffsetControl {}
        }

        Item {
            Layout.fillHeight: true
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing

            QQC2.Button {
                icon.name: "system-users"
                text: i18nc("@action:button", "Open page")
                onClicked: applicationWindow().openPage("GroupPage")
            }
            Item {
                Layout.fillWidth: true
            }
            LeaveGroupButton {}
        }
    }
}
