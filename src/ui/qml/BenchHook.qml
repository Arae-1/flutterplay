// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.flutterplay.app

/// Drives a scripted benchmark session from FLUTTERPLAY_BENCH_SCRIPT and logs BENCH timing markers.
QtObject {
    id: root

    required property var window
    required property string scriptPath

    property bool firstWindowLogged: false
    property bool scriptLoaded: false
    property bool started: false
    property var steps: []
    property int stepIndex: -1
    property string activeCommand: ""
    property string subState: ""

    property int scrollTargetSteps: 0
    property int scrollStepIndex: 0
    property string scrollPhase: "down"
    property var scrollGrid: null

    property Connections windowConnections: Connections {
        target: root.window

        function onVisibleChanged(): void {
            root.checkFirstWindow();
        }
    }

    property Connections backendConnections: Connections {
        target: Backend

        function onStateChanged(): void {
            root.checkLoadLibrary();
        }

        function onSyncingChanged(): void {
            root.checkLoadLibrary();
        }
    }

    property Connections controllerConnections: Connections {
        target: Player.controller

        function onPlayingChanged(): void {
            root.checkPlayStart();
        }
    }

    property Timer pollTimer: Timer {
        interval: 16
        repeat: true
        onTriggered: root.pollActiveStep()
    }

    property Timer scrollTimer: Timer {
        interval: 16
        repeat: true
        onTriggered: root.tickScroll()
    }

    property Timer idleTimer: Timer {
        repeat: false
        onTriggered: {
            root.emitMarker("session-end");
            root.activeCommand = "";
            root.subState = "";
            Qt.callLater(root.runNextStep);
        }
    }

    function emitMarker(name: string): void {
        console.log("BENCH " + name + " " + Date.now());
    }

    function checkFirstWindow(): void {
        if (!firstWindowLogged && window && window.visible) {
            firstWindowLogged = true;
            emitMarker("first-window");
            maybeStart();
        }
    }

    function loadScript(): void {
        const url = scriptPath.startsWith("file://") ? scriptPath : "file://" + scriptPath;
        const xhr = new XMLHttpRequest();
        xhr.onreadystatechange = function() {
            if (xhr.readyState !== XMLHttpRequest.DONE) {
                return;
            }
            if (xhr.status !== 200 && (xhr.status !== 0 || xhr.responseText.length === 0)) {
                console.error("BENCH failed to read script:", root.scriptPath, "status:", xhr.status);
                return;
            }
            root.steps = root.parseSteps(xhr.responseText);
            root.scriptLoaded = true;
            root.maybeStart();
        };
        xhr.open("GET", url, true);
        xhr.send();
    }

    function parseSteps(text: string): var {
        const parsed = [];
        const lines = text.split(/\r?\n/);
        for (let i = 0; i < lines.length; ++i) {
            const line = lines[i].trim();
            if (line.length === 0 || line.startsWith("#")) {
                continue;
            }
            const parts = line.split(/\s+/);
            parsed.push({
                cmd: parts[0],
                arg: parts.length > 1 ? parts[1] : ""
            });
        }
        return parsed;
    }

    function maybeStart(): void {
        if (!started && firstWindowLogged && scriptLoaded) {
            started = true;
            runNextStep();
        }
    }

    function findInTree(item: var, predicate: var): var {
        if (!item) {
            return null;
        }
        if (predicate(item)) {
            return item;
        }
        if (item.contentItem) {
            const found = findInTree(item.contentItem, predicate);
            if (found) {
                return found;
            }
        }
        const children = item.children;
        if (children) {
            for (let i = 0; i < children.length; ++i) {
                if (children[i] === item.contentItem) {
                    continue;
                }
                const found = findInTree(children[i], predicate);
                if (found) {
                    return found;
                }
            }
        }
        return null;
    }

    function findByObjectName(item: var, name: string): var {
        return findInTree(item, node => node.objectName === name);
    }

    function findListByEntity(item: var, entity: string): var {
        return findInTree(item, node => node.count !== undefined && node.model && node.model.entity === entity);
    }

    function runNextStep(): void {
        stepIndex += 1;
        if (stepIndex >= steps.length) {
            activeCommand = "";
            subState = "";
            return;
        }
        const step = steps[stepIndex];
        activeCommand = step.cmd;
        subState = "";

        if (step.cmd === "load-library") {
            pollTimer.start();
            checkLoadLibrary();
        } else if (step.cmd === "play-first-song") {
            window.openPage("AlbumsPage");
            subState = "wait-album-grid";
            pollTimer.start();
            pollActiveStep();
        } else if (step.cmd === "scroll") {
            const n = Math.max(1, parseInt(step.arg, 10) || 40);
            window.goBack();
            scrollTargetSteps = n;
            scrollStepIndex = 0;
            scrollPhase = "down";
            scrollGrid = null;
            scrollTimer.start();
        } else if (step.cmd === "idle") {
            const seconds = Math.max(0, parseFloat(step.arg) || 0);
            emitMarker("idle-start");
            idleTimer.interval = Math.max(0, Math.round(seconds * 1000));
            idleTimer.start();
        } else {
            console.warn("BENCH unknown command:", step.cmd);
            Qt.callLater(runNextStep);
        }
    }

    function checkLoadLibrary(): void {
        if (activeCommand !== "load-library") {
            return;
        }
        if (Backend.state !== Backend.Ready || Backend.syncing || !window || window.currentSection.length === 0 || window.currentSection === "SetupPage") {
            return;
        }
        if (window.currentSection !== "ArtistsPage") {
            window.openPage("ArtistsPage");
        }
        const page = window.pageStack ? window.pageStack.currentItem : null;
        const listView = findListByEntity(page, "artist");
        if (listView && !listView.model.loading && listView.model.totalCount > 0 && listView.count > 0) {
            pollTimer.stop();
            activeCommand = "";
            emitMarker("library-ready");
            Qt.callLater(runNextStep);
        }
    }

    function pollActiveStep(): void {
        if (activeCommand === "load-library") {
            checkLoadLibrary();
            return;
        }
        if (activeCommand !== "play-first-song") {
            pollTimer.stop();
            return;
        }
        const page = window && window.pageStack ? window.pageStack.currentItem : null;
        if (subState === "wait-album-grid") {
            const albumGrid = findByObjectName(page, "albumGrid");
            if (albumGrid && albumGrid.model && !albumGrid.model.loading && albumGrid.model.totalCount > 0 && albumGrid.count > 0) {
                const album = albumGrid.model.item(0);
                if (album && album.id) {
                    subState = "wait-song-list";
                    window.openAlbum(album.id, album.name, "");
                }
            }
        } else if (subState === "wait-song-list") {
            const songList = findByObjectName(page, "songList");
            if (songList && songList.count > 0) {
                subState = "wait-playing";
                songList.playRow(0);
                checkPlayStart();
            }
        } else if (subState === "wait-playing") {
            checkPlayStart();
        }
    }

    function checkPlayStart(): void {
        if (activeCommand === "play-first-song" && subState === "wait-playing" && Player.controller.playing === true) {
            pollTimer.stop();
            activeCommand = "";
            subState = "";
            emitMarker("play-start");
            Qt.callLater(runNextStep);
        }
    }

    function tickScroll(): void {
        if (activeCommand !== "scroll") {
            scrollTimer.stop();
            return;
        }
        if (!scrollGrid) {
            const page = window && window.pageStack ? window.pageStack.currentItem : null;
            scrollGrid = findByObjectName(page, "albumGrid");
            if (!scrollGrid) {
                return;
            }
        }
        const stepPx = Math.max(40, scrollGrid.cellHeight / 3);
        const maxY = Math.max(0, scrollGrid.contentHeight - scrollGrid.height);
        if (scrollPhase === "down") {
            scrollGrid.contentY = Math.min(maxY, scrollGrid.contentY + stepPx);
            scrollStepIndex += 1;
            if (scrollStepIndex >= scrollTargetSteps) {
                scrollPhase = "up";
                scrollStepIndex = 0;
            }
        } else {
            scrollGrid.contentY = Math.max(0, scrollGrid.contentY - stepPx);
            scrollStepIndex += 1;
            if (scrollGrid.contentY <= 0 || scrollStepIndex >= scrollTargetSteps) {
                scrollGrid.contentY = 0;
                scrollTimer.stop();
                scrollGrid = null;
                activeCommand = "";
                emitMarker("scroll-end");
                Qt.callLater(runNextStep);
            }
        }
    }

    Component.onCompleted: {
        checkFirstWindow();
        loadScript();
    }
}
