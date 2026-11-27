// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The module of the side panel with the lyrics of the song that plays. Synced lyrics show the current line in the colour of the
/// highlight and keep it in the middle of the list. A click on a line seeks to its start. Unsynced lyrics are plain text.
PanelModule {
    moduleId: "lyrics"
    title: i18nc("@title:tab side panel", "Lyrics")
    iconName: "view-media-lyrics"
    component: Item {
        id: view

        /// How long after the last scroll of the user the list follows the song again, at the next change of the line.
        property int resumeDelay: 4000
        /// The list keeps the current line in the middle. A scroll by the user stops this until the user presses "Follow",
        /// or until the line changes after a pause of "resumeDelay".
        property bool following: true
        property double lastUserScroll: 0

        // The lookup runs only while the module is on the screen. The panel deletes the content when the module is hidden.
        Component.onCompleted: Lyrics.active = true
        Component.onDestruction: Lyrics.active = false

        function centreCurrentLine(animated: bool): void {
            const row = Lyrics.currentIndex;
            if (row < 0 || !Lyrics.synced) {
                return;
            }
            const item = list.itemAtIndex(row);
            if (!item) {
                list.positionViewAtIndex(row, ListView.Center);
                return;
            }
            const minimum = list.originY - list.topMargin;
            const maximum = list.originY + list.contentHeight - list.height + list.bottomMargin;
            const target = Math.max(minimum, Math.min(maximum, item.y + item.height / 2 - list.height / 2));
            scrollAnimation.stop();
            if (animated) {
                scrollAnimation.to = target;
                scrollAnimation.start();
            } else {
                list.contentY = target;
            }
        }

        Connections {
            target: Lyrics

            function onCurrentIndexChanged(): void {
                if (!view.following && Date.now() - view.lastUserScroll > view.resumeDelay) {
                    view.following = true;
                }
                if (view.following) {
                    view.centreCurrentLine(true);
                }
            }

            function onLinesChanged(): void {
                view.following = true;
                // The delegates exist after the model has reset.
                Qt.callLater(view.centreCurrentLine, false);
            }
        }

        QQC2.BusyIndicator {
            objectName: "lyricsBusy"
            anchors.centerIn: parent
            running: Lyrics.loading
            visible: Lyrics.loading
        }

        Kirigami.PlaceholderMessage {
            objectName: "lyricsEmpty"
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: !Lyrics.loading && !Lyrics.hasLyrics
            text: i18nc("@info:placeholder", "No lyrics")
        }

        ListView {
            id: list

            objectName: "lyricsList"
            anchors.fill: parent
            visible: Lyrics.hasLyrics
            clip: true
            model: Lyrics.lines
            boundsBehavior: Flickable.StopAtBounds
            // The first and the last line can reach the middle.
            topMargin: Lyrics.synced ? height / 2 : Kirigami.Units.largeSpacing
            bottomMargin: Lyrics.synced ? height / 2 : Kirigami.Units.largeSpacing
            // The margins change with the height. Centre after they have changed.
            onHeightChanged: {
                if (view.following) {
                    Qt.callLater(view.centreCurrentLine, false);
                }
            }

            // Any move by the user (drag, flick, wheel) stops the automatic scroll.
            onMovementStarted: {
                scrollAnimation.stop();
                if (Lyrics.synced) {
                    view.following = false;
                    view.lastUserScroll = Date.now();
                }
            }
            onMovementEnded: view.lastUserScroll = Date.now()

            QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

            NumberAnimation {
                id: scrollAnimation

                target: list
                property: "contentY"
                duration: Kirigami.Units.longDuration
                easing.type: Easing.InOutQuad
            }

            delegate: Item {
                id: line

                required property int index
                required property string text
                required property bool hasCues

                readonly property bool current: Lyrics.synced && index === Lyrics.currentIndex

                objectName: "lyricLine_" + index
                width: ListView.view.width
                implicitHeight: label.implicitHeight + Kirigami.Units.smallSpacing * 2

                QQC2.Label {
                    id: label

                    objectName: "lyricLabel_" + line.index
                    anchors.fill: parent
                    anchors.leftMargin: Kirigami.Units.largeSpacing
                    anchors.rightMargin: Kirigami.Units.largeSpacing
                    verticalAlignment: Text.AlignVCenter
                    horizontalAlignment: Lyrics.synced ? Text.AlignHCenter : Text.AlignLeft
                    wrapMode: Text.Wrap
                    textFormat: line.current && line.hasCues ? Text.RichText : Text.PlainText
                    text: line.current && line.hasCues
                        ? Lyrics.richTextForLine(
                            line.index,
                            Lyrics.positionMs,
                            Kirigami.Theme.highlightColor,
                            Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.6))
                        : line.text
                    color: line.current ? Kirigami.Theme.highlightColor : Kirigami.Theme.textColor
                    opacity: !Lyrics.synced || line.current ? 1 : 0.6
                }

                HoverHandler {
                    id: hover

                    enabled: Lyrics.synced
                    cursorShape: Lyrics.canSeek ? Qt.PointingHandCursor : Qt.ArrowCursor
                }
                TapHandler {
                    enabled: Lyrics.synced && Lyrics.canSeek
                    onTapped: Lyrics.seekToLine(line.index)
                }
                QQC2.ToolTip.visible: hover.hovered && Lyrics.synced && !Lyrics.canSeek
                QQC2.ToolTip.text: i18nc("@info:tooltip", "Only the host of the group can seek.")
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }
        }

        QQC2.Button {
            objectName: "lyricsFollowButton"
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: Kirigami.Units.largeSpacing
            visible: Lyrics.synced && !view.following && Lyrics.currentIndex >= 0
            icon.name: "go-jump"
            text: i18nc("@action:button", "Follow")
            onClicked: {
                view.following = true;
                view.centreCurrentLine(true);
            }
        }
    }
}
