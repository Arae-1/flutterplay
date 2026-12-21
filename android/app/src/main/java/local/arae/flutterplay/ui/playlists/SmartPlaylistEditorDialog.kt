// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.playlists

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenu
import androidx.compose.material3.ExposedDropdownMenuAnchorType
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R

/** Test tags for [SmartPlaylistEditorDialog]. */
object SmartPlaylistEditorTags {
    const val NameField = "smart-playlist-name"
    const val CommentField = "smart-playlist-comment"
    const val PublicSwitch = "smart-playlist-public"
    const val AddRule = "smart-playlist-add-rule"
    const val RawJsonField = "smart-playlist-raw-json"
    const val Confirm = "smart-playlist-confirm"
}

/**
 * Material 3 dialog for creating or editing a Navidrome smart playlist.
 * When [initialRulesJson] contains nested or unsupported expressions, it opens in raw JSON mode
 * so existing rules are preserved without loss.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SmartPlaylistEditorDialog(
    title: String,
    confirmLabel: String,
    initialName: String = "",
    initialComment: String = "",
    initialPublic: Boolean = false,
    initialRulesJson: String = "",
    onDismiss: () -> Unit,
    onSave: (name: String, comment: String, public: Boolean, rulesJson: String) -> Unit,
) {
    val parsed = remember(initialRulesJson) { SmartPlaylistRules.parse(initialRulesJson) }
    var name by remember { mutableStateOf(initialName) }
    var comment by remember { mutableStateOf(initialComment) }
    var isPublic by remember { mutableStateOf(initialPublic) }
    var rawMode by remember { mutableStateOf(parsed is ParsedSmartRules.Raw) }
    var criteria by remember {
        mutableStateOf(
            when (parsed) {
                is ParsedSmartRules.Structured -> parsed.criteria
                is ParsedSmartRules.Raw -> SmartPlaylistRules.defaultCriteria()
            },
        )
    }
    var rawJson by remember {
        mutableStateOf(
            when (parsed) {
                is ParsedSmartRules.Raw -> parsed.json
                is ParsedSmartRules.Structured -> SmartPlaylistRules.serialize(parsed.criteria)
            },
        )
    }
    var limitText by remember { mutableStateOf(criteria.limit?.toString().orEmpty()) }
    var errorMessage by remember { mutableStateOf<String?>(null) }

    val saveClicked: () -> Unit = {
        val trimmedName = name.trim()
        if (trimmedName.isEmpty()) {
            errorMessage = "Name is required."
        } else if (rawMode) {
            val validationError = SmartPlaylistRules.validateRawJson(rawJson)
            if (validationError != null) {
                errorMessage = validationError
            } else {
                errorMessage = null
                onSave(trimmedName, comment.trim(), isPublic, rawJson.trim())
            }
        } else {
            val parsedLimit = if (limitText.isBlank()) null else limitText.trim().toIntOrNull()
            if (limitText.isNotBlank() && (parsedLimit == null || parsedLimit <= 0)) {
                errorMessage = "Limit must be a positive number."
            } else {
                val finalCriteria = criteria.copy(limit = parsedLimit)
                val validationError = SmartPlaylistRules.validate(finalCriteria)
                if (validationError != null) {
                    errorMessage = validationError
                } else {
                    errorMessage = null
                    onSave(trimmedName, comment.trim(), isPublic, SmartPlaylistRules.serialize(finalCriteria))
                }
            }
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 480.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                OutlinedTextField(
                    value = name,
                    onValueChange = {
                        name = it
                        errorMessage = null
                    },
                    label = { Text(stringResource(R.string.picker_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().testTag(SmartPlaylistEditorTags.NameField),
                )
                OutlinedTextField(
                    value = comment,
                    onValueChange = { comment = it },
                    label = { Text(stringResource(R.string.smart_playlist_comment)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().testTag(SmartPlaylistEditorTags.CommentField),
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = stringResource(R.string.playlist_public),
                        style = MaterialTheme.typography.bodyLarge,
                        color = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.weight(1f).padding(end = 12.dp),
                    )
                    Switch(
                        checked = isPublic,
                        onCheckedChange = { isPublic = it },
                        modifier = Modifier.testTag(SmartPlaylistEditorTags.PublicSwitch),
                    )
                }

                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)

                Text(
                    text = stringResource(R.string.smart_playlist_rules),
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurface,
                )

                SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                    SegmentedButton(
                        selected = !rawMode,
                        onClick = {
                            if (rawMode) {
                                when (val reparsed = SmartPlaylistRules.parse(rawJson)) {
                                    is ParsedSmartRules.Structured -> {
                                        criteria = reparsed.criteria
                                        limitText = reparsed.criteria.limit?.toString().orEmpty()
                                        rawMode = false
                                        errorMessage = null
                                    }
                                    is ParsedSmartRules.Raw -> {
                                        errorMessage = "JSON uses expressions that require raw mode."
                                    }
                                }
                            }
                        },
                        shape = SegmentedButtonDefaults.itemShape(index = 0, count = 2),
                        label = { Text(stringResource(R.string.smart_playlist_visual_mode), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    )
                    SegmentedButton(
                        selected = rawMode,
                        onClick = {
                            if (!rawMode) {
                                val parsedLimit = limitText.trim().toIntOrNull()
                                rawJson = SmartPlaylistRules.serialize(criteria.copy(limit = parsedLimit))
                                rawMode = true
                                errorMessage = null
                            }
                        },
                        shape = SegmentedButtonDefaults.itemShape(index = 1, count = 2),
                        label = { Text(stringResource(R.string.smart_playlist_raw_mode), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    )
                }

                if (rawMode) {
                    OutlinedTextField(
                        value = rawJson,
                        onValueChange = {
                            rawJson = it
                            errorMessage = null
                        },
                        label = { Text(stringResource(R.string.smart_playlist_raw_json)) },
                        textStyle = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                        minLines = 6,
                        maxLines = 12,
                        modifier = Modifier.fillMaxWidth().testTag(SmartPlaylistEditorTags.RawJsonField),
                    )
                } else {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = stringResource(R.string.smart_playlist_match),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        SingleChoiceSegmentedButtonRow(modifier = Modifier.weight(1f)) {
                            SmartMatch.entries.forEachIndexed { index, match ->
                                SegmentedButton(
                                    selected = criteria.match == match,
                                    onClick = { criteria = criteria.copy(match = match) },
                                    shape = SegmentedButtonDefaults.itemShape(index = index, count = SmartMatch.entries.size),
                                    label = { Text(match.label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                )
                            }
                        }
                    }

                    criteria.rules.forEachIndexed { index, rule ->
                        SmartRuleRow(
                            rule = rule,
                            canRemove = criteria.rules.size > 1,
                            onUpdate = { updated ->
                                criteria = criteria.copy(
                                    rules = criteria.rules.toMutableList().also { it[index] = updated },
                                )
                                errorMessage = null
                            },
                            onRemove = {
                                criteria = criteria.copy(
                                    rules = criteria.rules.toMutableList().also { it.removeAt(index) },
                                )
                                errorMessage = null
                            },
                        )
                    }

                    FilledTonalButton(
                        onClick = {
                            criteria = criteria.copy(rules = criteria.rules + SmartRule())
                            errorMessage = null
                        },
                        shapes = ButtonDefaults.shapes(),
                        modifier = Modifier.fillMaxWidth().testTag(SmartPlaylistEditorTags.AddRule),
                    ) {
                        Icon(painterResource(R.drawable.ic_add), contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text(stringResource(R.string.smart_playlist_add_rule))
                    }

                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)

                    ExposedSelectorField(
                        label = stringResource(R.string.smart_playlist_sort),
                        selectedLabel = SmartPlaylistRules.sortChoices.firstOrNull { it.first == criteria.sort }?.second
                            ?: criteria.sort,
                        options = SmartPlaylistRules.sortChoices,
                        onSelect = { selected -> criteria = criteria.copy(sort = selected) },
                        modifier = Modifier.fillMaxWidth(),
                    )

                    if (criteria.sort.isNotBlank()) {
                        SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                            SmartSortOrder.entries.forEachIndexed { index, order ->
                                SegmentedButton(
                                    selected = criteria.order == order,
                                    onClick = { criteria = criteria.copy(order = order) },
                                    shape = SegmentedButtonDefaults.itemShape(index = index, count = SmartSortOrder.entries.size),
                                    label = { Text(order.label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                )
                            }
                        }
                    }

                    OutlinedTextField(
                        value = limitText,
                        onValueChange = {
                            limitText = it.filter(Char::isDigit)
                            errorMessage = null
                        },
                        label = { Text(stringResource(R.string.smart_playlist_limit)) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }

                if (errorMessage != null) {
                    Spacer(Modifier.height(2.dp))
                    Text(
                        text = errorMessage.orEmpty(),
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = saveClicked,
                enabled = name.isNotBlank(),
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.testTag(SmartPlaylistEditorTags.Confirm),
            ) {
                Text(confirmLabel)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, shapes = ButtonDefaults.shapes()) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SmartRuleRow(
    rule: SmartRule,
    canRemove: Boolean,
    onUpdate: (SmartRule) -> Unit,
    onRemove: () -> Unit,
) {
    val operators = remember(rule.field.type) { SmartOperator.forType(rule.field.type) }
    Surface(
        color = MaterialTheme.colorScheme.surfaceContainer,
        shape = RoundedCornerShape(12.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ExposedSelectorField(
                    label = stringResource(R.string.smart_playlist_field),
                    selectedLabel = rule.field.label,
                    options = SmartField.entries.map { it.key to it.label },
                    onSelect = { key ->
                        val nextField = SmartField.fromKey(key) ?: return@ExposedSelectorField
                        val nextOps = SmartOperator.forType(nextField.type)
                        val nextOp = if (rule.operator in nextOps) rule.operator else nextOps.first()
                        val nextValue = when {
                            nextField.type == SmartFieldType.Boolean -> "true"
                            nextField.type != rule.field.type -> ""
                            else -> rule.value
                        }
                        onUpdate(SmartRule(field = nextField, operator = nextOp, value = nextValue, rangeEnd = ""))
                    },
                    modifier = Modifier.weight(1f),
                )
                if (canRemove) {
                    IconButton(onClick = onRemove) {
                        Icon(
                            painterResource(R.drawable.ic_delete),
                            contentDescription = stringResource(R.string.smart_playlist_remove_rule),
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                }
            }

            ExposedSelectorField(
                label = stringResource(R.string.smart_playlist_operator),
                selectedLabel = rule.operator.label,
                options = operators.map { it.key to it.label },
                onSelect = { key ->
                    val nextOp = SmartOperator.fromKey(key) ?: return@ExposedSelectorField
                    onUpdate(rule.copy(operator = nextOp, rangeEnd = if (nextOp.isRange) rule.rangeEnd else ""))
                },
                modifier = Modifier.fillMaxWidth(),
            )

            when {
                rule.operator.takesNoValue -> Unit
                rule.operator.isRange -> {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        OutlinedTextField(
                            value = rule.value,
                            onValueChange = { onUpdate(rule.copy(value = it)) },
                            label = { Text(stringResource(R.string.smart_playlist_range_from)) },
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                            modifier = Modifier.weight(1f),
                        )
                        OutlinedTextField(
                            value = rule.rangeEnd,
                            onValueChange = { onUpdate(rule.copy(rangeEnd = it)) },
                            label = { Text(stringResource(R.string.smart_playlist_range_to)) },
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
                rule.field.type == SmartFieldType.Boolean -> {
                    SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                        SegmentedButton(
                            selected = rule.value == "true",
                            onClick = { onUpdate(rule.copy(value = "true")) },
                            shape = SegmentedButtonDefaults.itemShape(index = 0, count = 2),
                            label = { Text(stringResource(R.string.smart_playlist_true)) },
                        )
                        SegmentedButton(
                            selected = rule.value == "false",
                            onClick = { onUpdate(rule.copy(value = "false")) },
                            shape = SegmentedButtonDefaults.itemShape(index = 1, count = 2),
                            label = { Text(stringResource(R.string.smart_playlist_false)) },
                        )
                    }
                }
                rule.operator.isRelativeDays -> {
                    OutlinedTextField(
                        value = rule.value,
                        onValueChange = { onUpdate(rule.copy(value = it.filter(Char::isDigit))) },
                        label = { Text(stringResource(R.string.smart_playlist_days)) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                rule.field.type == SmartFieldType.Numeric -> {
                    OutlinedTextField(
                        value = rule.value,
                        onValueChange = { onUpdate(rule.copy(value = it)) },
                        label = { Text(stringResource(R.string.smart_playlist_value)) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                rule.field.type == SmartFieldType.Date -> {
                    OutlinedTextField(
                        value = rule.value,
                        onValueChange = { onUpdate(rule.copy(value = it)) },
                        label = { Text(stringResource(R.string.smart_playlist_date)) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                else -> {
                    OutlinedTextField(
                        value = rule.value,
                        onValueChange = { onUpdate(rule.copy(value = it)) },
                        label = { Text(stringResource(R.string.smart_playlist_value)) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ExposedSelectorField(
    label: String,
    selectedLabel: String,
    options: List<Pair<String, String>>,
    onSelect: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    var expanded by remember { mutableStateOf(false) }
    ExposedDropdownMenuBox(
        expanded = expanded,
        onExpandedChange = { expanded = it },
        modifier = modifier,
    ) {
        OutlinedTextField(
            value = selectedLabel,
            onValueChange = {},
            readOnly = true,
            singleLine = true,
            label = { Text(label) },
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = expanded) },
            colors = ExposedDropdownMenuDefaults.outlinedTextFieldColors(),
            modifier = Modifier
                .menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable)
                .fillMaxWidth(),
        )
        ExposedDropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
        ) {
            options.forEach { (key, optionLabel) ->
                DropdownMenuItem(
                    text = { Text(optionLabel) },
                    onClick = {
                        expanded = false
                        onSelect(key)
                    },
                    contentPadding = ExposedDropdownMenuDefaults.ItemContentPadding,
                )
            }
        }
    }
}
