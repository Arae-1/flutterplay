// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// A small window with the song that plays and the buttons of the player. It is not a mode of the main window. The main window
/// makes one instance and shows it again. A close of the window only hides it. The application does not quit and the main window
/// does not hide.
QQC2.ApplicationWindow {
    id: root

    /// The platform can keep a window above the others when the application asks. A Wayland compositor decides this alone:
    /// the protocol for application windows (xdg-shell) has no request for it, and Qt does not send the flag to the compositor.
    property bool keepOnTopAvailable: !Qt.platform.pluginName.startsWith("wayland")
    /// The platform lets the application read and set the position of the window. A Wayland compositor places the windows itself.
    property bool positionRemembered: Qt.platform.pluginName === "xcb"
    readonly property bool keepOnTop: keepOnTopAvailable && AppSettings.miniPlayerKeepOnTop
    readonly property var controller: Player.controller

    /// The user asks for the main window (a double click on the cover or on the text).
    signal mainWindowRequested

    /// Show the window at its stored position, or hide it when it is on the screen.
    function toggle(): void {
        if (visible) {
            close();
        } else {
            open();
        }
    }

    function open(): void {
        if (positionRemembered && AppSettings.miniPlayerHasPosition && isOnAScreen(AppSettings.miniPlayerPosition)) {
            x = AppSettings.miniPlayerPosition.x;
            y = AppSettings.miniPlayerPosition.y;
        }
        show();
        requestActivate();
        AppSettings.miniPlayerOpen = true;
    }

    /// A stored position can be off the screen, for example when the user removed a monitor.
    function isOnAScreen(position: point): bool {
        for (const screen of Qt.application.screens) {
            if (position.x >= screen.virtualX && position.x < screen.virtualX + screen.width && position.y >= screen.virtualY && position.y < screen.virtualY + screen.height) {
                return true;
            }
        }
        return false;
    }

    title: i18nc("@title:window", "Mini player")
    visible: false
    // The main window declares this window. Qt then makes the main window the transient parent, and the window manager minimizes a
    // transient window with its parent. The mini player must stay when the main window is minimized, so it has no parent.
    transientParent: null
    flags: Qt.Window | (keepOnTop ? Qt.WindowStaysOnTopHint : 0)
    // The height is fixed. The width can change between a small and a large value.
    minimumWidth: Kirigami.Units.gridUnit * 16
    maximumWidth: Kirigami.Units.gridUnit * 33
    width: Math.min(maximumWidth, Math.max(minimumWidth, AppSettings.miniPlayerWidth > 0 ? AppSettings.miniPlayerWidth : Kirigami.Units.gridUnit * 20))
    height: content.implicitHeight
    minimumHeight: content.implicitHeight
    maximumHeight: content.implicitHeight

    // A close hides the window. The state "open" is only for the next start.
    onClosing: AppSettings.miniPlayerOpen = false
    onWidthChanged: if (visible) storeTimer.restart()
    onXChanged: if (visible && positionRemembered) storeTimer.restart()
    onYChanged: if (visible && positionRemembered) storeTimer.restart()

    // The size and the position change in many small steps while the user drags. The file gets the last value.
    Timer {
        id: storeTimer

        interval: 500
        onTriggered: {
            AppSettings.miniPlayerWidth = root.width;
            if (root.positionRemembered) {
                AppSettings.miniPlayerPosition = Qt.point(root.x, root.y);
            }
        }
    }

    background: Rectangle {
        color: Kirigami.Theme.backgroundColor
    }

    Item {
        id: content

        anchors.fill: parent
        implicitHeight: info.implicitHeight + 2 * Kirigami.Units.smallSpacing

        VisualiserView {
            objectName: "miniVisualiserBackdrop"
            anchors.fill: parent
            visible: Visualiser.enabled && Visualiser.showInMiniPlayer
            backdropMode: true
            interactive: false
        }

        RowLayout {
            anchors.fill: parent
            spacing: 0

            CoverArt {
                Layout.preferredWidth: content.height
                Layout.preferredHeight: content.height
                coverArtId: root.controller.hasSong ? root.controller.currentSong.coverArtKey : ""

                TapHandler {
                    onDoubleTapped: root.mainWindowRequested()
                }
            }

            ColumnLayout {
                id: info

                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.leftMargin: Kirigami.Units.largeSpacing
                Layout.rightMargin: Kirigami.Units.smallSpacing
                spacing: 0

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    // The box takes the width that the window has. A line that is wider than the box scrolls.
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 0
                        Layout.alignment: Qt.AlignVCenter
                        spacing: 0

                        ScrollingText {
                            objectName: "miniTitle"
                            Layout.fillWidth: true
                            text: root.controller.hasSong ? root.controller.currentSong.title : ""
                            albumId: root.controller.hasSong ? Player.currentLinks.albumId : ""
                            songId: root.controller.hasSong ? root.controller.currentSong.id : ""
                            pageTitle: root.controller.hasSong ? root.controller.currentSong.albumName : ""
                            font.bold: true
                        }
                        ScrollingText {
                            objectName: "miniArtist"
                            Layout.fillWidth: true
                            text: root.controller.hasSong ? root.controller.currentSong.artistName : ""
                            artistId: Player.currentLinks.artistId
                            opacity: 0.7
                        }

                        TapHandler {
                            onDoubleTapped: root.mainWindowRequested()
                        }
                    }

                    // The tool tip sits on a wrapper, because a button that is off does not get the hover.
                    Item {
                        objectName: "keepOnTopRow"
                        readonly property string hint: root.keepOnTopAvailable ? keepOnTopButton.text : i18nc("@info:tooltip", "Not available on Wayland")

                        Layout.alignment: Qt.AlignTop
                        implicitWidth: keepOnTopButton.implicitWidth
                        implicitHeight: keepOnTopButton.implicitHeight

                        HoverHandler {
                            id: keepOnTopHover
                        }
                        ModeToggle {
                            id: keepOnTopButton

                            objectName: "keepOnTopButton"
                            enabled: root.keepOnTopAvailable
                            active: root.keepOnTop
                            icon.name: "window-keep-above"
                            text: i18nc("@action:button", "Keep on top")
                            onActivated: AppSettings.miniPlayerKeepOnTop = !AppSettings.miniPlayerKeepOnTop
                        }

                        QQC2.ToolTip.text: hint
                        QQC2.ToolTip.visible: keepOnTopHover.hovered && !keepOnTopButton.enabled
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                }

                Item {
                    Layout.fillHeight: true
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 0

                    TransportButtons {
                        objectName: "miniTransport"
                        showStop: false
                    }
                    Item {
                        Layout.fillWidth: true
                    }
                    CurrentFavoriteButton {
                        objectName: "miniFavoriteButton"
                    }
                }

                SeekBar {
                    objectName: "miniSeekBar"
                    Layout.fillWidth: true
                }
            }
        }
    }

    Shortcut {
        sequence: AppShortcuts.miniPlayer
        enabled: AppShortcuts.miniPlayer.length > 0
        onActivated: root.toggle()
    }
    Shortcut {
        sequence: AppShortcuts.playPause
        enabled: AppShortcuts.playPause.length > 0
        onActivated: root.controller.togglePlayPause()
    }
    Shortcut {
        sequence: AppShortcuts.next
        enabled: AppShortcuts.next.length > 0
        onActivated: root.controller.next()
    }
    Shortcut {
        sequence: AppShortcuts.previous
        enabled: AppShortcuts.previous.length > 0
        onActivated: root.controller.previous()
    }
    Shortcut {
        sequence: AppShortcuts.stop
        enabled: AppShortcuts.stop.length > 0
        onActivated: root.controller.stop()
    }
    Shortcut {
        sequence: AppShortcuts.volumeUp
        enabled: AppShortcuts.volumeUp.length > 0
        onActivated: root.controller.stepVolume(1)
    }
    Shortcut {
        sequence: AppShortcuts.volumeDown
        enabled: AppShortcuts.volumeDown.length > 0
        onActivated: root.controller.stepVolume(-1)
    }
    Shortcut {
        sequence: AppShortcuts.speedUp
        enabled: AppShortcuts.speedUp.length > 0
        onActivated: root.controller.stepSpeed(1)
    }
    Shortcut {
        sequence: AppShortcuts.speedDown
        enabled: AppShortcuts.speedDown.length > 0
        onActivated: root.controller.stepSpeed(-1)
    }
    Shortcut {
        sequence: AppShortcuts.sleepTimer
        enabled: AppShortcuts.sleepTimer.length > 0
        onActivated: SleepTimer.toggle()
    }
}
