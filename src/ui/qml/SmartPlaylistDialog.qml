// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The dialog that creates or edits a Navidrome smart playlist.
Kirigami.Dialog {
    id: root

    property bool editing: false
    property string playlistId: ""
    property bool rawMode: false
    property string rawWarning: ""

    readonly property var fieldDefs: [
        { key: "title", label: i18nc("@item:inlistbox smart playlist field", "Title"), kind: "text" },
        { key: "artist", label: i18nc("@item:inlistbox smart playlist field", "Artist"), kind: "text" },
        { key: "album", label: i18nc("@item:inlistbox smart playlist field", "Album"), kind: "text" },
        { key: "albumartist", label: i18nc("@item:inlistbox smart playlist field", "Album artist"), kind: "text" },
        { key: "genre", label: i18nc("@item:inlistbox smart playlist field", "Genre"), kind: "text" },
        { key: "year", label: i18nc("@item:inlistbox smart playlist field", "Year"), kind: "number" },
        { key: "rating", label: i18nc("@item:inlistbox smart playlist field", "Rating"), kind: "number" },
        { key: "loved", label: i18nc("@item:inlistbox smart playlist field", "Loved"), kind: "bool" },
        { key: "playcount", label: i18nc("@item:inlistbox smart playlist field", "Play count"), kind: "number" },
        { key: "lastplayed", label: i18nc("@item:inlistbox smart playlist field", "Last played"), kind: "date" },
        { key: "dateadded", label: i18nc("@item:inlistbox smart playlist field", "Date added"), kind: "date" },
        { key: "datemodified", label: i18nc("@item:inlistbox smart playlist field", "Date modified"), kind: "date" },
        { key: "duration", label: i18nc("@item:inlistbox smart playlist field", "Duration (s)"), kind: "number" },
        { key: "bitrate", label: i18nc("@item:inlistbox smart playlist field", "Bitrate"), kind: "number" },
        { key: "filetype", label: i18nc("@item:inlistbox smart playlist field", "File type"), kind: "text" },
        { key: "bpm", label: i18nc("@item:inlistbox smart playlist field", "BPM"), kind: "number" },
        { key: "comment", label: i18nc("@item:inlistbox smart playlist field", "Comment"), kind: "text" },
        { key: "compilation", label: i18nc("@item:inlistbox smart playlist field", "Compilation"), kind: "bool" },
        { key: "hascoverart", label: i18nc("@item:inlistbox smart playlist field", "Has cover art"), kind: "bool" }
    ]

    readonly property var operatorsByKind: ({
        text: [
            { key: "contains", label: i18nc("@item:inlistbox operator", "contains") },
            { key: "notContains", label: i18nc("@item:inlistbox operator", "does not contain") },
            { key: "is", label: i18nc("@item:inlistbox operator", "is") },
            { key: "isNot", label: i18nc("@item:inlistbox operator", "is not") },
            { key: "startsWith", label: i18nc("@item:inlistbox operator", "starts with") },
            { key: "endsWith", label: i18nc("@item:inlistbox operator", "ends with") },
            { key: "isMissing", label: i18nc("@item:inlistbox operator", "is missing") },
            { key: "isPresent", label: i18nc("@item:inlistbox operator", "is present") }
        ],
        number: [
            { key: "is", label: i18nc("@item:inlistbox operator", "is") },
            { key: "isNot", label: i18nc("@item:inlistbox operator", "is not") },
            { key: "gt", label: i18nc("@item:inlistbox operator", "greater than") },
            { key: "lt", label: i18nc("@item:inlistbox operator", "less than") },
            { key: "inTheRange", label: i18nc("@item:inlistbox operator", "in the range") }
        ],
        date: [
            { key: "inTheLast", label: i18nc("@item:inlistbox operator", "in the last (days)") },
            { key: "notInTheLast", label: i18nc("@item:inlistbox operator", "not in the last (days)") },
            { key: "before", label: i18nc("@item:inlistbox operator", "before") },
            { key: "after", label: i18nc("@item:inlistbox operator", "after") }
        ],
        bool: [
            { key: "is", label: i18nc("@item:inlistbox operator", "is") }
        ]
    })

    readonly property var sortDefs: [
        { key: "", label: i18nc("@item:inlistbox sort field", "Default") },
        { key: "title", label: i18nc("@item:inlistbox sort field", "Title") },
        { key: "artist", label: i18nc("@item:inlistbox sort field", "Artist") },
        { key: "album", label: i18nc("@item:inlistbox sort field", "Album") },
        { key: "year", label: i18nc("@item:inlistbox sort field", "Year") },
        { key: "rating", label: i18nc("@item:inlistbox sort field", "Rating") },
        { key: "playcount", label: i18nc("@item:inlistbox sort field", "Play count") },
        { key: "lastplayed", label: i18nc("@item:inlistbox sort field", "Last played") },
        { key: "dateadded", label: i18nc("@item:inlistbox sort field", "Date added") },
        { key: "duration", label: i18nc("@item:inlistbox sort field", "Duration") },
        { key: "random", label: i18nc("@item:inlistbox sort field", "Random") }
    ]

    readonly property var orderDefs: [
        { key: "asc", label: i18nc("@item:inlistbox sort order", "Ascending") },
        { key: "desc", label: i18nc("@item:inlistbox sort order", "Descending") }
    ]

    function fieldDefFor(fieldKey: string): var {
        const lower = (fieldKey || "").toLowerCase();
        for (let i = 0; i < fieldDefs.length; ++i) {
            if (fieldDefs[i].key === lower) {
                return fieldDefs[i];
            }
        }
        return null;
    }

    function fieldIndex(fieldKey: string): int {
        const lower = (fieldKey || "").toLowerCase();
        for (let i = 0; i < fieldDefs.length; ++i) {
            if (fieldDefs[i].key === lower) {
                return i;
            }
        }
        return 0;
    }

    function operatorsForField(fieldKey: string): var {
        const def = fieldDefFor(fieldKey);
        return operatorsByKind[def ? def.kind : "text"];
    }

    function operatorIndex(fieldKey: string, opKey: string): int {
        const ops = operatorsForField(fieldKey);
        for (let i = 0; i < ops.length; ++i) {
            if (ops[i].key === opKey) {
                return i;
            }
        }
        return 0;
    }

    function sortIndex(sortKey: string): int {
        const lower = (sortKey || "").toLowerCase();
        for (let i = 0; i < sortDefs.length; ++i) {
            if (sortDefs[i].key === lower) {
                return i;
            }
        }
        return 0;
    }

    function resetDefaults(): void {
        rawMode = false;
        rawWarning = "";
        rawJsonArea.text = "";
        nameField.text = "";
        commentField.text = "";
        publicCheck.checked = false;
        matchCombo.currentIndex = 0;
        sortCombo.currentIndex = 0;
        orderCombo.currentIndex = 0;
        limitSpin.value = 0;
        rulesModel.clear();
        addRule("title", "contains", "", "");
    }

    function addRule(fieldKey: string, opKey: string, valueText: string, value2Text: string): void {
        rulesModel.append({
            fieldKey: fieldKey,
            opKey: opKey,
            valueText: valueText,
            value2Text: value2Text
        });
    }

    function openCreate(): void {
        editing = false;
        playlistId = "";
        resetDefaults();
        open();
    }

    function openEdit(targetPlaylistId: string, currentName: string, currentComment: string, currentIsPublic: bool, currentRulesJson: string): void {
        editing = true;
        playlistId = targetPlaylistId;
        resetDefaults();
        nameField.text = currentName || "";
        commentField.text = currentComment || "";
        publicCheck.checked = currentIsPublic === true;
        if (currentRulesJson && currentRulesJson.trim().length > 0) {
            if (!loadRulesFromJson(currentRulesJson)) {
                rawMode = true;
                rawJsonArea.text = currentRulesJson;
            }
        }
        open();
    }

    function loadRulesFromJson(jsonText: string): bool {
        let parsed;
        try {
            parsed = JSON.parse(jsonText);
        } catch (e) {
            rawWarning = i18nc("@info", "The existing rules are not valid JSON. Edit them directly below.");
            return false;
        }
        if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
            rawWarning = i18nc("@info", "The existing rules cannot be shown in the rule builder. Edit them directly below.");
            return false;
        }
        const hasAll = Object.prototype.hasOwnProperty.call(parsed, "all");
        const hasAny = Object.prototype.hasOwnProperty.call(parsed, "any");
        if (hasAll === hasAny) {
            rawWarning = i18nc("@info", "The existing rules use a structure outside the rule builder. Edit them directly below.");
            return false;
        }
        const list = hasAll ? parsed.all : parsed.any;
        if (!Array.isArray(list) || list.length === 0) {
            rawWarning = i18nc("@info", "The existing rules use a structure outside the rule builder. Edit them directly below.");
            return false;
        }

        const loaded = [];
        for (let i = 0; i < list.length; ++i) {
            const cond = list[i];
            if (!cond || typeof cond !== "object" || Array.isArray(cond)) {
                rawWarning = i18nc("@info", "The existing rules contain nested or unsupported conditions. Edit them directly below.");
                return false;
            }
            const opKeys = Object.keys(cond);
            if (opKeys.length !== 1) {
                rawWarning = i18nc("@info", "The existing rules contain nested or unsupported conditions. Edit them directly below.");
                return false;
            }
            const opKey = opKeys[0];
            if (opKey === "all" || opKey === "any") {
                rawWarning = i18nc("@info", "The existing rules contain nested groups. Edit them directly below.");
                return false;
            }
            const operand = cond[opKey];
            if (!operand || typeof operand !== "object" || Array.isArray(operand)) {
                rawWarning = i18nc("@info", "The existing rules contain unsupported conditions. Edit them directly below.");
                return false;
            }
            const fieldKeys = Object.keys(operand);
            if (fieldKeys.length !== 1) {
                rawWarning = i18nc("@info", "The existing rules contain multi-field conditions. Edit them directly below.");
                return false;
            }
            const rawField = fieldKeys[0];
            const def = fieldDefFor(rawField);
            if (!def) {
                rawWarning = i18nc("@info", "The existing rules reference an unsupported field (“%1”). Edit them directly below.", rawField);
                return false;
            }
            const ops = operatorsByKind[def.kind];
            let opSupported = false;
            for (let j = 0; j < ops.length; ++j) {
                if (ops[j].key === opKey) {
                    opSupported = true;
                    break;
                }
            }
            if (!opSupported) {
                rawWarning = i18nc("@info", "The existing rules use an unsupported operator (“%1”). Edit them directly below.", opKey);
                return false;
            }
            const val = operand[rawField];
            let valueText = "";
            let value2Text = "";
            if (opKey === "inTheRange") {
                if (!Array.isArray(val) || val.length !== 2) {
                    rawWarning = i18nc("@info", "The existing rules contain an unsupported range value. Edit them directly below.");
                    return false;
                }
                valueText = String(val[0]);
                value2Text = String(val[1]);
            } else if (opKey === "isMissing" || opKey === "isPresent") {
                valueText = "";
            } else if (def.kind === "bool") {
                valueText = val === true || val === "true" ? "true" : "false";
            } else {
                valueText = val !== undefined && val !== null ? String(val) : "";
            }
            loaded.push({
                fieldKey: def.key,
                opKey: opKey,
                valueText: valueText,
                value2Text: value2Text
            });
        }

        matchCombo.currentIndex = hasAll ? 0 : 1;
        rulesModel.clear();
        for (let i = 0; i < loaded.length; ++i) {
            rulesModel.append(loaded[i]);
        }
        if (typeof parsed.sort === "string") {
            sortCombo.currentIndex = sortIndex(parsed.sort);
        }
        if (parsed.order === "desc") {
            orderCombo.currentIndex = 1;
        } else {
            orderCombo.currentIndex = 0;
        }
        if (typeof parsed.limit === "number" && parsed.limit > 0) {
            limitSpin.value = Math.floor(parsed.limit);
        } else {
            limitSpin.value = 0;
        }
        return true;
    }

    function buildRulesJson(): string {
        if (rawMode) {
            return rawJsonArea.text.trim();
        }
        const conditions = [];
        for (let i = 0; i < rulesModel.count; ++i) {
            const row = rulesModel.get(i);
            const def = fieldDefFor(row.fieldKey);
            const kind = def ? def.kind : "text";
            const opKey = row.opKey;
            const fieldKey = row.fieldKey;
            let value;
            if (opKey === "isMissing" || opKey === "isPresent") {
                value = true;
            } else if (opKey === "inTheRange") {
                const minVal = Number(row.valueText);
                const maxVal = Number(row.value2Text);
                value = [isNaN(minVal) ? 0 : minVal, isNaN(maxVal) ? 0 : maxVal];
            } else if (opKey === "inTheLast" || opKey === "notInTheLast") {
                const days = parseInt(row.valueText, 10);
                value = isNaN(days) ? 0 : days;
            } else if (kind === "number") {
                const num = Number(row.valueText);
                value = isNaN(num) ? 0 : num;
            } else if (kind === "bool") {
                value = row.valueText === "true";
            } else {
                value = row.valueText;
            }
            const fieldObj = {};
            fieldObj[fieldKey] = value;
            const cond = {};
            cond[opKey] = fieldObj;
            conditions.push(cond);
        }
        const result = {};
        result[matchCombo.currentIndex === 0 ? "all" : "any"] = conditions;
        const sortKey = sortDefs[sortCombo.currentIndex].key;
        if (sortKey.length > 0) {
            result.sort = sortKey;
            result.order = orderDefs[orderCombo.currentIndex].key;
        }
        if (limitSpin.value > 0) {
            result.limit = limitSpin.value;
        }
        return JSON.stringify(result);
    }

    function canConfirm(): bool {
        if (nameField.text.trim().length === 0) {
            return false;
        }
        if (rawMode) {
            try {
                const parsed = JSON.parse(rawJsonArea.text);
                return parsed !== null && typeof parsed === "object" && !Array.isArray(parsed);
            } catch (e) {
                return false;
            }
        }
        return rulesModel.count > 0;
    }

    function confirm(): void {
        if (!canConfirm()) {
            return;
        }
        const name = nameField.text.trim();
        const comment = commentField.text.trim();
        const isPublic = publicCheck.checked;
        const rulesJson = buildRulesJson();
        if (editing) {
            Playlists.updateSmartPlaylist(playlistId, name, comment, isPublic, rulesJson);
        } else {
            Playlists.createSmartPlaylist(name, comment, isPublic, rulesJson);
        }
        close();
    }

    objectName: "smartPlaylistDialog"
    title: editing ? i18nc("@title:dialog", "Edit smart playlist") : i18nc("@title:dialog", "New smart playlist")
    preferredWidth: Kirigami.Units.gridUnit * 38
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            objectName: "smartPlaylistConfirmAction"
            text: root.editing ? i18nc("@action:button", "Save") : i18nc("@action:button", "Create")
            icon.name: root.editing ? "document-save" : "list-add"
            enabled: root.canConfirm()
            onTriggered: root.confirm()
        }
    ]
    onOpened: nameField.forceActiveFocus()

    ListModel {
        id: rulesModel
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Kirigami.FormLayout {
            Layout.fillWidth: true

            QQC2.TextField {
                id: nameField

                objectName: "smartPlaylistNameField"
                Kirigami.FormData.label: i18nc("@label:textbox", "Name:")
                Layout.fillWidth: true
                placeholderText: i18nc("@info:placeholder", "Playlist name")
                maximumLength: 128
            }

            QQC2.TextField {
                id: commentField

                objectName: "smartPlaylistCommentField"
                Kirigami.FormData.label: i18nc("@label:textbox", "Comment:")
                Layout.fillWidth: true
                placeholderText: i18nc("@info:placeholder", "Optional")
            }

            QQC2.CheckBox {
                id: publicCheck

                objectName: "smartPlaylistPublicCheck"
                text: i18nc("@option:check", "Share with other users")
            }
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            visible: root.rawMode && root.rawWarning.length > 0
            type: Kirigami.MessageType.Warning
            text: root.rawWarning
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: root.rawMode
            spacing: Kirigami.Units.smallSpacing

            QQC2.Label {
                text: i18nc("@label:textbox", "Rules JSON:")
            }

            QQC2.ScrollView {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 10

                QQC2.TextArea {
                    id: rawJsonArea

                    objectName: "smartPlaylistRawJsonArea"
                    font.family: "monospace"
                    wrapMode: TextEdit.Wrap
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: !root.rawMode
            spacing: Kirigami.Units.smallSpacing

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                QQC2.Label {
                    text: i18nc("@label:listbox", "Match:")
                }

                QQC2.ComboBox {
                    id: matchCombo

                    objectName: "smartPlaylistMatchCombo"
                    model: [
                        i18nc("@item:inlistbox match mode", "All"),
                        i18nc("@item:inlistbox match mode", "Any")
                    ]
                }

                Item {
                    Layout.fillWidth: true
                }

                QQC2.Button {
                    objectName: "smartPlaylistAddRuleButton"
                    icon.name: "list-add"
                    text: i18nc("@action:button", "Add rule")
                    onClicked: root.addRule("title", "contains", "", "")
                }
            }

            Repeater {
                model: rulesModel

                delegate: RowLayout {
                    id: ruleRow

                    required property int index
                    required property string fieldKey
                    required property string opKey
                    required property string valueText
                    required property string value2Text

                    readonly property var fieldDef: root.fieldDefFor(fieldKey)
                    readonly property string kind: fieldDef ? fieldDef.kind : "text"
                    readonly property var ops: root.operatorsForField(fieldKey)
                    readonly property bool needsNoValue: opKey === "isMissing" || opKey === "isPresent"
                    readonly property bool isRange: opKey === "inTheRange"
                    readonly property bool isDays: opKey === "inTheLast" || opKey === "notInTheLast"
                    readonly property bool isNumberInput: !needsNoValue && !isRange && (isDays || kind === "number")
                    readonly property bool isBoolInput: !needsNoValue && kind === "bool"
                    readonly property bool isTextInput: !needsNoValue && !isRange && !isNumberInput && !isBoolInput

                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    QQC2.ComboBox {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 8.5
                        model: root.fieldDefs
                        textRole: "label"
                        valueRole: "key"
                        currentIndex: root.fieldIndex(ruleRow.fieldKey)
                        onActivated: idx => {
                            const nextField = root.fieldDefs[idx].key;
                            const nextOps = root.operatorsForField(nextField);
                            const nextOp = nextOps[0].key;
                            const nextDef = root.fieldDefFor(nextField);
                            rulesModel.setProperty(ruleRow.index, "fieldKey", nextField);
                            rulesModel.setProperty(ruleRow.index, "opKey", nextOp);
                            rulesModel.setProperty(ruleRow.index, "valueText", nextDef && nextDef.kind === "bool" ? "true" : "");
                            rulesModel.setProperty(ruleRow.index, "value2Text", "");
                        }
                    }

                    QQC2.ComboBox {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 9.5
                        model: ruleRow.ops
                        textRole: "label"
                        valueRole: "key"
                        currentIndex: root.operatorIndex(ruleRow.fieldKey, ruleRow.opKey)
                        onActivated: idx => {
                            const nextOp = ruleRow.ops[idx].key;
                            rulesModel.setProperty(ruleRow.index, "opKey", nextOp);
                        }
                    }

                    QQC2.TextField {
                        visible: ruleRow.isTextInput
                        Layout.fillWidth: true
                        text: ruleRow.valueText
                        placeholderText: ruleRow.kind === "date" ? "YYYY-MM-DD" : ""
                        onTextEdited: rulesModel.setProperty(ruleRow.index, "valueText", text)
                    }

                    QQC2.TextField {
                        visible: ruleRow.isNumberInput
                        Layout.fillWidth: true
                        text: ruleRow.valueText
                        inputMethodHints: Qt.ImhDigitsOnly
                        placeholderText: ruleRow.isDays ? i18nc("@info:placeholder", "Days") : ""
                        onTextEdited: rulesModel.setProperty(ruleRow.index, "valueText", text)
                    }

                    RowLayout {
                        visible: ruleRow.isRange
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        QQC2.TextField {
                            Layout.fillWidth: true
                            text: ruleRow.valueText
                            inputMethodHints: Qt.ImhDigitsOnly
                            placeholderText: i18nc("@info:placeholder", "Min")
                            onTextEdited: rulesModel.setProperty(ruleRow.index, "valueText", text)
                        }

                        QQC2.Label {
                            text: "–"
                        }

                        QQC2.TextField {
                            Layout.fillWidth: true
                            text: ruleRow.value2Text
                            inputMethodHints: Qt.ImhDigitsOnly
                            placeholderText: i18nc("@info:placeholder", "Max")
                            onTextEdited: rulesModel.setProperty(ruleRow.index, "value2Text", text)
                        }
                    }

                    QQC2.ComboBox {
                        visible: ruleRow.isBoolInput
                        Layout.fillWidth: true
                        model: [
                            { key: "true", label: i18nc("@item:inlistbox boolean", "True") },
                            { key: "false", label: i18nc("@item:inlistbox boolean", "False") }
                        ]
                        textRole: "label"
                        valueRole: "key"
                        currentIndex: ruleRow.valueText === "false" ? 1 : 0
                        onActivated: idx => rulesModel.setProperty(ruleRow.index, "valueText", idx === 0 ? "true" : "false")
                    }

                    Item {
                        visible: ruleRow.needsNoValue
                        Layout.fillWidth: true
                    }

                    QQC2.ToolButton {
                        icon.name: "list-remove"
                        enabled: rulesModel.count > 1
                        QQC2.ToolTip.text: i18nc("@info:tooltip", "Remove rule")
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                        onClicked: rulesModel.remove(ruleRow.index)
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: Kirigami.Units.smallSpacing
                spacing: Kirigami.Units.smallSpacing

                QQC2.Label {
                    text: i18nc("@label:listbox", "Sort:")
                }

                QQC2.ComboBox {
                    id: sortCombo

                    objectName: "smartPlaylistSortCombo"
                    Layout.fillWidth: true
                    model: root.sortDefs
                    textRole: "label"
                    valueRole: "key"
                }

                QQC2.ComboBox {
                    id: orderCombo

                    objectName: "smartPlaylistOrderCombo"
                    enabled: sortCombo.currentIndex > 0
                    model: root.orderDefs
                    textRole: "label"
                    valueRole: "key"
                }

                QQC2.Label {
                    text: i18nc("@label:spinbox", "Limit:")
                }

                QQC2.SpinBox {
                    id: limitSpin

                    objectName: "smartPlaylistLimitSpin"
                    from: 0
                    to: 10000
                    editable: true
                }
            }
        }
    }
}
