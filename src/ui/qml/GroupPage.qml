// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// Everything about the group: starting and joining, and, in a group, the members, the join key, the mode, the suggestions,
/// and the settings of this device. The module "Group" of the side panel shows an overview of the same state.
Kirigami.ScrollablePage {
    id: page

    readonly property var group: Player.group
    readonly property bool hosting: group.role === GroupPlayback.Host
    readonly property bool suggestionsShown: group.mode === GroupMode.HostControl

    objectName: "groupPage"
    title: i18nc("@title", "Listen together")

    HostGroupDialog {
        id: hostDialog
    }
    JoinGroupDialog {
        id: joinDialog
    }

    // A text field for the copy of the join key. The text of a label cannot be copied to the clipboard.
    TextEdit {
        id: clipboardHelper

        visible: false
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Kirigami.PlaceholderMessage {
            objectName: "notInGroup"
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.gridUnit * 3
            visible: !page.group.inGroup
            icon.name: "system-users"
            text: i18nc("@info:placeholder", "You are not in a group")

            // The buttons are one below the other, so the placeholder fits in a narrow window.
            ColumnLayout {
                Layout.alignment: Qt.AlignHCenter
                spacing: Kirigami.Units.smallSpacing

                QQC2.Button {
                    objectName: "hostGroupButton"
                    Layout.fillWidth: true
                    icon.name: "network-wireless"
                    text: i18nc("@action:button", "Host a group…")
                    enabled: Backend.offlineMode.groupAvailable
                    onClicked: hostDialog.open()
                }
                QQC2.Button {
                    objectName: "joinGroupButton"
                    Layout.fillWidth: true
                    icon.name: "list-add-user"
                    text: i18nc("@action:button", "Join a group…")
                    enabled: Backend.offlineMode.groupAvailable
                    onClicked: joinDialog.open()
                }
                QQC2.Label {
                    objectName: "groupUnavailableLabel"
                    Layout.alignment: Qt.AlignHCenter
                    visible: !Backend.offlineMode.groupAvailable
                    text: i18nc("@info", "Not available in offline mode")
                    opacity: 0.7
                }
            }
        }

        Kirigami.InlineMessage {
            objectName: "reconnectingMessage"
            Layout.fillWidth: true
            type: Kirigami.MessageType.Information
            visible: page.group.reconnecting
            text: GroupText.reconnecting()
        }

        Kirigami.InlineMessage {
            objectName: "otherServerMessage"
            Layout.fillWidth: true
            type: Kirigami.MessageType.Warning
            visible: page.group.inGroup && page.group.otherServerSuspected
            text: i18nc("@info", "This group may use a different server.")
        }

        RowLayout {
            Layout.fillWidth: true
            visible: page.group.inGroup
            spacing: Kirigami.Units.largeSpacing

            Kirigami.Heading {
                objectName: "groupHeading"
                Layout.fillWidth: true
                text: page.group.groupName
                elide: Text.ElideRight
            }
            LeaveGroupButton {}
        }

        GridLayout {
            Layout.fillWidth: true
            visible: page.group.inGroup
            columns: 2
            columnSpacing: Kirigami.Units.largeSpacing
            rowSpacing: Kirigami.Units.smallSpacing

            QQC2.Label {
                text: i18nc("@label", "Role:")
                opacity: 0.7
            }
            QQC2.Label {
                text: page.hosting ? i18nc("@info", "Host") : i18nc("@info", "Member")
            }

            QQC2.Label {
                text: i18nc("@label", "Mode:")
                opacity: 0.7
            }
            QQC2.ComboBox {
                id: modeBox

                objectName: "modeBox"
                // The box shrinks with the page and elides its text.
                Layout.fillWidth: true
                Layout.minimumWidth: Kirigami.Units.gridUnit * 6
                Layout.maximumWidth: Kirigami.Units.gridUnit * 20
                visible: page.hosting
                textRole: "text"
                valueRole: "value"
                model: [
                    {
                        text: GroupText.mode(GroupMode.Equal),
                        value: GroupMode.Equal
                    },
                    {
                        text: GroupText.mode(GroupMode.HostControl),
                        value: GroupMode.HostControl
                    }
                ]
                // The mode takes effect at once. The group object tells the new mode, and the box follows it.
                currentIndex: page.group.mode === GroupMode.Equal ? 0 : 1
                onActivated: index => page.group.setMode(currentValue)
            }
            QQC2.Label {
                objectName: "modeLabel"
                visible: !page.hosting
                text: GroupText.mode(page.group.mode)
            }

            QQC2.Label {
                text: i18nc("@label", "Address:")
                opacity: 0.7
                visible: page.group.inGroup && page.group.displayAddress !== ""
            }
            RowLayout {
                objectName: "addressRow"
                visible: page.group.inGroup && page.group.displayAddress !== ""

                TextEdit {
                    objectName: "addressLabel"
                    text: page.group.displayAddress
                    font.family: Kirigami.Theme.fixedWidthFont.family
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize
                    color: Kirigami.Theme.textColor
                    readOnly: true
                    selectByMouse: true
                    wrapMode: Text.NoWrap
                }
                QQC2.ToolButton {
                    objectName: "copyAddressButton"
                    icon.name: "edit-copy"
                    display: QQC2.AbstractButton.IconOnly
                    text: i18nc("@action:button", "Copy address")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: {
                        clipboardHelper.text = page.group.displayAddress;
                        clipboardHelper.selectAll();
                        clipboardHelper.copy();
                        applicationWindow().showPassiveNotification(i18nc("@info:status", "Address copied"));
                    }
                }
            }

            QQC2.Label {
                text: i18nc("@label", "Join key:")
                opacity: 0.7
                visible: page.hosting
            }
            RowLayout {
                objectName: "joinKeyRow"
                visible: page.hosting

                QQC2.Label {
                    objectName: "joinKeyLabel"
                    text: page.group.joinKey
                    font.family: Kirigami.Theme.fixedWidthFont.family
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.3
                    textFormat: Text.PlainText
                }
                QQC2.ToolButton {
                    objectName: "copyJoinKeyButton"
                    icon.name: "edit-copy"
                    display: QQC2.AbstractButton.IconOnly
                    text: i18nc("@action:button", "Copy join key")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: {
                        clipboardHelper.text = page.group.joinKey;
                        clipboardHelper.selectAll();
                        clipboardHelper.copy();
                        applicationWindow().showPassiveNotification(i18nc("@info:status", "Join key copied"));
                    }
                }
            }

        }

        Kirigami.Heading {
            level: 4
            Layout.fillWidth: true
            visible: page.group.inGroup
            text: i18nc("@title:group", "Members")
        }
        ColumnLayout {
            Layout.fillWidth: true
            visible: page.group.inGroup
            spacing: Kirigami.Units.smallSpacing

            Repeater {
                model: page.group.members

                delegate: RowLayout {
                    id: memberRow

                    required property int memberId
                    required property string name
                    required property bool isHost
                    required property bool isSelf

                    objectName: "memberRow"
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    Kirigami.Icon {
                        source: "user-others"
                        implicitWidth: Kirigami.Units.iconSizes.small
                        implicitHeight: implicitWidth
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        text: memberRow.isSelf ? i18nc("@info member name, you are this member", "%1 (you)", memberRow.name) : memberRow.name
                        elide: Text.ElideRight
                    }
                    QQC2.Label {
                        visible: memberRow.isHost
                        text: i18nc("@info", "Host")
                        opacity: 0.7
                    }
                    QQC2.ToolButton {
                        objectName: "kickButton"
                        visible: page.hosting && !memberRow.isHost
                        icon.name: "im-kick-user"
                        text: i18nc("@action:button", "Kick")
                        onClicked: page.group.kick(memberRow.memberId)
                        QQC2.ToolTip.text: i18nc("@info:tooltip", "Remove this member. The join key changes.")
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                }
            }

        }

        Kirigami.Heading {
            level: 4
            Layout.fillWidth: true
            visible: page.group.inGroup && page.suggestionsShown
            text: i18nc("@title:group", "Suggestions")
        }
        ColumnLayout {
            Layout.fillWidth: true
            visible: page.group.inGroup && page.suggestionsShown
            spacing: Kirigami.Units.largeSpacing

            QQC2.Label {
                objectName: "noSuggestions"
                visible: page.group.suggestionCount === 0
                opacity: 0.7
                text: i18nc("@info", "No suggestions")
            }
            Repeater {
                model: page.suggestionsShown ? page.group.suggestions : null

                delegate: ColumnLayout {
                    id: suggestionRow

                    required property int suggestionId
                    required property string memberName
                    required property string songId
                    required property string title
                    required property string artist
                    required property string album
                    required property bool isOwn

                    // The ids come from the own library, or from the server. A song that the own library does not have stays plain text.
                    readonly property string artistId: Player.currentLinks.revision >= 0 ? Player.currentLinks.artistIdOf(songId) : ""
                    readonly property string albumId: Player.currentLinks.revision >= 0 ? Player.currentLinks.albumIdOf(songId) : ""

                    objectName: "suggestionRow"
                    Layout.fillWidth: true
                    spacing: 0
                    Component.onCompleted: Player.currentLinks.request(songId)

                    NameLink {
                        objectName: "suggestionTitleLink"
                        Layout.fillWidth: true
                        text: suggestionRow.title
                        albumId: suggestionRow.albumId
                        songId: suggestionRow.songId
                        pageTitle: suggestionRow.album
                    }
                    NameLine {
                        objectName: "suggestionArtistLink"
                        Layout.fillWidth: true
                        artistName: suggestionRow.artist
                        artistId: suggestionRow.artistId
                        secondText: i18nc("@info the member who suggested the song", "suggested by %1", suggestionRow.memberName)
                        separator: i18nc("@info:separator between the artist and the member who suggested the song", " · ")
                        opacity: 0.7
                    }
                    Flow {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        QQC2.Button {
                            objectName: "acceptNextButton"
                            visible: page.hosting
                            icon.name: "media-skip-forward"
                            text: i18nc("@action:button", "Add next")
                            onClicked: page.group.accept(suggestionRow.suggestionId, false)
                        }
                        QQC2.Button {
                            objectName: "acceptEndButton"
                            visible: page.hosting
                            icon.name: "media-playlist-append"
                            text: i18nc("@action:button", "Add to end")
                            onClicked: page.group.accept(suggestionRow.suggestionId, true)
                        }
                        QQC2.Button {
                            objectName: "rejectButton"
                            visible: page.hosting
                            icon.name: "dialog-cancel"
                            text: i18nc("@action:button", "Reject")
                            onClicked: page.group.reject(suggestionRow.suggestionId)
                        }
                        QQC2.Button {
                            objectName: "withdrawButton"
                            visible: !page.hosting && suggestionRow.isOwn
                            icon.name: "edit-undo"
                            text: i18nc("@action:button", "Withdraw")
                            onClicked: page.group.withdraw(suggestionRow.suggestionId)
                        }
                    }
                }
            }

        }

        Kirigami.Heading {
            level: 4
            Layout.fillWidth: true
            visible: page.group.inGroup
            text: i18nc("@title:group", "This device")
        }
        GridLayout {
            Layout.fillWidth: true
            visible: page.group.inGroup
            columns: 2
            columnSpacing: Kirigami.Units.largeSpacing
            rowSpacing: Kirigami.Units.smallSpacing

            QQC2.Label {
                text: i18nc("@label", "Mute:")
                opacity: 0.7
            }
            QQC2.Switch {
                objectName: "muteSwitch"
                checked: page.group.mute
                onToggled: page.group.mute = checked
            }
            QQC2.Label {
                text: i18nc("@label", "Audio offset:")
                opacity: 0.7
                visible: !page.hosting
            }
            LatencyOffsetControl {
                visible: !page.hosting
            }
        }
    }
}
