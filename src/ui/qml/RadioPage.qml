// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The page "Radio": internet radio stations on the server.
Kirigami.Page {
    id: root

    title: i18nc("@title", "Radio")
    padding: 0
    actions: [
        Kirigami.Action {
            objectName: "addRadioStationAction"
            icon.name: "list-add"
            text: i18nc("@action:button", "Add station…")
            enabled: !Backend.offlineMode.offline
            tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : ""
            onTriggered: stationDialog.openAdd()
        },
        RefreshAction {
            onTriggered: Radio.refresh()
        }
    ]

    RadioStationDialog {
        id: stationDialog
    }

    ListView {
        id: list

        objectName: "radioStationsList"
        /// The width without the scroll bar. The scroll bar covers the right edge of the view.
        readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

        anchors.fill: parent
        clip: true
        keyNavigationEnabled: true
        activeFocusOnTab: true
        reuseItems: true
        bottomMargin: selectionBar.visible ? selectionBar.height : 0
        model: Radio

        function deleteSelected(): void {
            const indices = selection.selectedIndices();
            for (let i = 0; i < indices.length; ++i) {
                const station = Radio.item(indices[i]);
                if (station && station.id) {
                    Radio.deleteStation(station.id);
                }
            }
            selection.clear();
        }

        SelectionModel {
            id: selection

            itemCount: list.count
            model: Radio
            idForIndex: i => {
                const s = Radio.item(i);
                return s ? s.id : "";
            }
        }

        Keys.onPressed: event => {
            if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_A) {
                selection.selectAll();
                event.accepted = true;
            }
        }
        Keys.onEscapePressed: event => {
            if (selection.hasSelection) {
                selection.clear();
                event.accepted = true;
            } else {
                event.accepted = false;
            }
        }
        Keys.onDeletePressed: event => {
            if (!Backend.offlineMode.offline && selection.hasSelection) {
                list.deleteSelected();
                event.accepted = true;
            }
        }

        delegate: QQC2.ItemDelegate {
            id: delegate

            required property int index
            required property string id
            required property string name
            required property string streamUrl
            required property string homePageUrl
            required property string coverArtId

            readonly property bool isCurrentStation: Player.controller.hasSong && Player.controller.currentSong.radio && Player.controller.currentSong.id === id
            readonly property bool canPlayRow: !Backend.offlineMode.offline && !Player.group.inGroup
            readonly property string playDisabledReason: Backend.offlineMode.offline
                ? i18nc("@info:tooltip", "Not available in offline mode")
                : (Player.group.inGroup ? i18nc("@info:tooltip", "Not available in a group") : "")
            readonly property bool validHomePage: homePageUrl.length > 0 && Radio.isValidStreamUrl(homePageUrl)

            width: list.contentAreaWidth
            highlighted: (ListView.isCurrentItem && list.activeFocus) || (selection.revision >= 0 && selection.isSelected(index))
            opacity: Backend.offlineMode.offline ? 0.5 : 1
            onClicked: {
                list.currentIndex = index;
                if (!selection.handleClick(index, Qt.application.keyboardModifiers) && canPlayRow) {
                    Radio.playStation(index);
                }
            }
            Keys.onReturnPressed: {
                if (canPlayRow) {
                    Radio.playStation(index);
                }
            }
            Keys.onEnterPressed: {
                if (canPlayRow) {
                    Radio.playStation(index);
                }
            }

            contentItem: RowLayout {
                spacing: Kirigami.Units.largeSpacing

                CoverArt {
                    visible: list.contentAreaWidth >= Kirigami.Units.gridUnit * 14
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 3
                    Layout.preferredHeight: Kirigami.Units.gridUnit * 3
                    coverArtId: delegate.coverArtId
                    fallbackIcon: "radio"
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    spacing: 2

                    QQC2.Label {
                        objectName: "radioNameLabel"
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: delegate.name
                        elide: Text.ElideRight
                        font.bold: delegate.isCurrentStation
                    }

                    QQC2.Label {
                        objectName: "radioStreamUrlLabel"
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: delegate.streamUrl
                        elide: Text.ElideRight
                        font: Kirigami.Theme.smallFont
                        opacity: 0.7
                    }

                    Item {
                        id: homePageLink

                        objectName: "radioHomePageLink"
                        visible: delegate.validHomePage
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        implicitWidth: homePageLabel.implicitWidth
                        implicitHeight: homePageLabel.implicitHeight
                        activeFocusOnTab: visible

                        Keys.onReturnPressed: event => {
                            event.accepted = true;
                            Qt.openUrlExternally(delegate.homePageUrl);
                        }
                        Keys.onEnterPressed: event => {
                            event.accepted = true;
                            Qt.openUrlExternally(delegate.homePageUrl);
                        }

                        QQC2.Label {
                            id: homePageLabel

                            width: Math.min(implicitWidth, parent.width)
                            text: delegate.homePageUrl
                            elide: Text.ElideRight
                            font.pointSize: Kirigami.Theme.smallFont.pointSize
                            font.underline: homePageArea.containsMouse || homePageLink.activeFocus
                            color: (homePageArea.containsMouse || homePageLink.activeFocus) ? Kirigami.Theme.linkColor : Kirigami.Theme.textColor
                            opacity: 0.85

                            MouseArea {
                                id: homePageArea

                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: Qt.openUrlExternally(delegate.homePageUrl)
                            }
                        }
                    }
                }

                QQC2.ToolButton {
                    objectName: "radioPlayButton"
                    icon.name: "media-playback-start"
                    display: QQC2.AbstractButton.IconOnly
                    enabled: delegate.canPlayRow
                    text: i18nc("@action:button", "Play station")
                    QQC2.ToolTip.text: delegate.canPlayRow ? text : delegate.playDisabledReason
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: {
                        list.currentIndex = delegate.index;
                        Radio.playStation(delegate.index);
                    }
                }

                QQC2.ToolButton {
                    objectName: "radioEditButton"
                    icon.name: "document-edit"
                    display: QQC2.AbstractButton.IconOnly
                    enabled: !Backend.offlineMode.offline
                    text: i18nc("@action:button", "Edit station")
                    QQC2.ToolTip.text: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: stationDialog.openEdit(delegate.id, delegate.name, delegate.streamUrl, delegate.homePageUrl)
                }

                QQC2.ToolButton {
                    objectName: "radioDeleteButton"
                    icon.name: "edit-delete"
                    display: QQC2.AbstractButton.IconOnly
                    enabled: !Backend.offlineMode.offline
                    text: i18nc("@action:button", "Delete station")
                    QQC2.ToolTip.text: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: Radio.deleteStation(delegate.id)
                }
            }
        }

        Kirigami.PlaceholderMessage {
            objectName: "radioPlaceholder"
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: Radio.loaded && Radio.count === 0
            icon.name: "radio"
            text: i18nc("@info:placeholder", "No radio stations")
        }

        QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

        SelectionBar {
            id: selectionBar

            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            selection: selection

            QQC2.ToolButton {
                icon.name: "edit-delete"
                text: i18nc("@action:button", "Delete")
                display: selectionBar.width > Kirigami.Units.gridUnit * 28 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
                enabled: !Backend.offlineMode.offline
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                onClicked: list.deleteSelected()
            }
        }
    }
}
