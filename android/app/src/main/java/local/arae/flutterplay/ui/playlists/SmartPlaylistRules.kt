// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.playlists

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put

enum class SmartFieldType {
    Text,
    Numeric,
    Date,
    Boolean,
}

enum class SmartMatch(val key: String, val label: String) {
    All("all", "All"),
    Any("any", "Any"),
}

enum class SmartSortOrder(val key: String, val label: String) {
    Asc("asc", "Ascending"),
    Desc("desc", "Descending"),
}

enum class SmartField(val key: String, val label: String, val type: SmartFieldType) {
    Title("title", "Title", SmartFieldType.Text),
    Artist("artist", "Artist", SmartFieldType.Text),
    Album("album", "Album", SmartFieldType.Text),
    AlbumArtist("albumartist", "Album artist", SmartFieldType.Text),
    Genre("genre", "Genre", SmartFieldType.Text),
    Year("year", "Year", SmartFieldType.Numeric),
    Rating("rating", "Rating", SmartFieldType.Numeric),
    Loved("loved", "Loved", SmartFieldType.Boolean),
    PlayCount("playcount", "Play count", SmartFieldType.Numeric),
    LastPlayed("lastplayed", "Last played", SmartFieldType.Date),
    DateAdded("dateadded", "Date added", SmartFieldType.Date),
    DateModified("datemodified", "Date modified", SmartFieldType.Date),
    Duration("duration", "Duration (s)", SmartFieldType.Numeric),
    Bitrate("bitrate", "Bitrate (kbps)", SmartFieldType.Numeric),
    FileType("filetype", "File type", SmartFieldType.Text),
    Bpm("bpm", "BPM", SmartFieldType.Numeric),
    Comment("comment", "Comment", SmartFieldType.Text),
    Compilation("compilation", "Compilation", SmartFieldType.Boolean),
    HasCoverArt("hascoverart", "Has cover art", SmartFieldType.Boolean);

    companion object {
        fun fromKey(key: String): SmartField? = entries.firstOrNull { it.key == key }
    }
}

enum class SmartOperator(val key: String, val label: String) {
    Contains("contains", "contains"),
    NotContains("notContains", "does not contain"),
    Is("is", "is"),
    IsNot("isNot", "is not"),
    StartsWith("startsWith", "starts with"),
    EndsWith("endsWith", "ends with"),
    IsMissing("isMissing", "is missing"),
    IsPresent("isPresent", "is present"),
    Gt("gt", "greater than"),
    Lt("lt", "less than"),
    InTheRange("inTheRange", "in the range"),
    InTheLast("inTheLast", "in the last (days)"),
    NotInTheLast("notInTheLast", "not in the last (days)"),
    Before("before", "before (YYYY-MM-DD)"),
    After("after", "after (YYYY-MM-DD)");

    val takesNoValue: Boolean
        get() = this == IsMissing || this == IsPresent

    val isRange: Boolean
        get() = this == InTheRange

    val isRelativeDays: Boolean
        get() = this == InTheLast || this == NotInTheLast

    companion object {
        fun fromKey(key: String): SmartOperator? = entries.firstOrNull { it.key == key }

        fun forType(type: SmartFieldType): List<SmartOperator> = when (type) {
            SmartFieldType.Text -> listOf(Contains, NotContains, Is, IsNot, StartsWith, EndsWith, IsMissing, IsPresent)
            SmartFieldType.Numeric -> listOf(Is, IsNot, Gt, Lt, InTheRange)
            SmartFieldType.Date -> listOf(InTheLast, NotInTheLast, Before, After)
            SmartFieldType.Boolean -> listOf(Is)
        }
    }
}

data class SmartRule(
    val field: SmartField = SmartField.Title,
    val operator: SmartOperator = SmartOperator.forType(SmartField.Title.type).first(),
    val value: String = "",
    val rangeEnd: String = "",
)

data class SmartPlaylistCriteria(
    val match: SmartMatch = SmartMatch.All,
    val rules: List<SmartRule> = listOf(SmartRule()),
    val sort: String = "",
    val order: SmartSortOrder = SmartSortOrder.Asc,
    val limit: Int? = null,
    val limitPercent: Int? = null,
)

sealed interface ParsedSmartRules {
    data class Structured(val criteria: SmartPlaylistCriteria) : ParsedSmartRules
    data class Raw(val json: String) : ParsedSmartRules
}

object SmartPlaylistRules {
    private val KnownTopLevelKeys = setOf("all", "any", "sort", "order", "limit", "limitPercent")

    private val ValidOperators = setOf(
        "is",
        "isNot",
        "gt",
        "lt",
        "before",
        "after",
        "contains",
        "notContains",
        "startsWith",
        "endsWith",
        "inTheRange",
        "inTheLast",
        "notInTheLast",
        "inPlaylist",
        "notInPlaylist",
        "isMissing",
        "isPresent",
    )

    val sortChoices: List<Pair<String, String>> = buildList {
        add("" to "Default")
        add("random" to "Random")
        SmartField.entries.forEach { add(it.key to it.label) }
    }

    fun defaultCriteria(): SmartPlaylistCriteria = SmartPlaylistCriteria(
        match = SmartMatch.All,
        rules = listOf(SmartRule(field = SmartField.Loved, operator = SmartOperator.Is, value = "true")),
    )

    fun parse(json: String): ParsedSmartRules {
        val trimmed = json.trim()
        if (trimmed.isEmpty()) return ParsedSmartRules.Structured(defaultCriteria())

        val root = runCatching { Json.parseToJsonElement(trimmed) }.getOrNull() as? JsonObject
            ?: return ParsedSmartRules.Raw(trimmed)

        if (root.keys.any { it !in KnownTopLevelKeys }) {
            return ParsedSmartRules.Raw(trimmed)
        }

        val hasAll = root.containsKey("all")
        val hasAny = root.containsKey("any")
        if (hasAll == hasAny) return ParsedSmartRules.Raw(trimmed)

        val match = if (hasAll) SmartMatch.All else SmartMatch.Any
        val items = root[match.key] as? JsonArray ?: return ParsedSmartRules.Raw(trimmed)
        if (items.isEmpty()) return ParsedSmartRules.Raw(trimmed)

        val parsedRules = ArrayList<SmartRule>(items.size)
        for (item in items) {
            val rule = parseRule(item as? JsonObject ?: return ParsedSmartRules.Raw(trimmed))
                ?: return ParsedSmartRules.Raw(trimmed)
            parsedRules.add(rule)
        }

        val sort = when (val sortEl = root["sort"]) {
            null -> ""
            is JsonPrimitive -> {
                val s = sortEl.contentOrNull ?: return ParsedSmartRules.Raw(trimmed)
                if (s.isNotEmpty() && s != "random" && SmartField.fromKey(s) == null) {
                    return ParsedSmartRules.Raw(trimmed)
                }
                s
            }
            else -> return ParsedSmartRules.Raw(trimmed)
        }

        val order = when (val orderEl = root["order"]) {
            null -> SmartSortOrder.Asc
            is JsonPrimitive -> when (orderEl.contentOrNull) {
                "asc" -> SmartSortOrder.Asc
                "desc" -> SmartSortOrder.Desc
                else -> return ParsedSmartRules.Raw(trimmed)
            }
            else -> return ParsedSmartRules.Raw(trimmed)
        }

        val limit = when (val limitEl = root["limit"]) {
            null -> null
            is JsonPrimitive -> limitEl.intOrNull ?: return ParsedSmartRules.Raw(trimmed)
            else -> return ParsedSmartRules.Raw(trimmed)
        }

        val limitPercent = when (val pctEl = root["limitPercent"]) {
            null -> null
            is JsonPrimitive -> {
                val n = pctEl.intOrNull ?: return ParsedSmartRules.Raw(trimmed)
                if (n !in 1..100) return ParsedSmartRules.Raw(trimmed)
                n
            }
            else -> return ParsedSmartRules.Raw(trimmed)
        }

        return ParsedSmartRules.Structured(
            SmartPlaylistCriteria(
                match = match,
                rules = parsedRules,
                sort = sort,
                order = order,
                limit = limit,
                limitPercent = limitPercent,
            ),
        )
    }

    private fun parseRule(obj: JsonObject): SmartRule? {
        if (obj.containsKey("all") || obj.containsKey("any")) return null
        if (obj.size != 1) return null

        val (opKey, operand) = obj.entries.first()
        val operator = SmartOperator.fromKey(opKey) ?: return null
        val fields = operand as? JsonObject ?: return null
        if (fields.size != 1) return null

        val (fieldKey, rawVal) = fields.entries.first()
        val field = SmartField.fromKey(fieldKey) ?: return null
        if (operator !in SmartOperator.forType(field.type)) return null

        return when {
            operator.takesNoValue -> SmartRule(field = field, operator = operator)
            operator.isRange -> {
                val arr = rawVal as? JsonArray ?: return null
                if (arr.size != 2) return null
                val start = (arr[0] as? JsonPrimitive)?.takeIf { !it.isString }?.contentOrNull ?: return null
                val end = (arr[1] as? JsonPrimitive)?.takeIf { !it.isString }?.contentOrNull ?: return null
                SmartRule(field = field, operator = operator, value = start, rangeEnd = end)
            }
            field.type == SmartFieldType.Boolean -> {
                val prim = rawVal as? JsonPrimitive ?: return null
                val boolVal = prim.booleanOrNull
                    ?: prim.contentOrNull?.lowercase()?.let {
                        when (it) {
                            "true" -> true
                            "false" -> false
                            else -> null
                        }
                    }
                    ?: return null
                SmartRule(field = field, operator = operator, value = boolVal.toString())
            }
            field.type == SmartFieldType.Numeric || operator.isRelativeDays -> {
                val prim = rawVal as? JsonPrimitive ?: return null
                val numText = if (!prim.isString) prim.contentOrNull else prim.contentOrNull?.takeIf { it.toDoubleOrNull() != null }
                numText ?: return null
                SmartRule(field = field, operator = operator, value = numText)
            }
            else -> {
                val prim = rawVal as? JsonPrimitive ?: return null
                val text = prim.contentOrNull ?: return null
                SmartRule(field = field, operator = operator, value = text)
            }
        }
    }

    fun serialize(criteria: SmartPlaylistCriteria): String {
        val obj = buildJsonObject {
            put(
                criteria.match.key,
                buildJsonArray {
                    criteria.rules.forEach { rule ->
                        add(serializeRule(rule))
                    }
                },
            )
            if (criteria.sort.isNotBlank()) {
                put("sort", criteria.sort)
                put("order", criteria.order.key)
            }
            criteria.limit?.let { put("limit", it) }
            criteria.limitPercent?.let { put("limitPercent", it) }
        }
        return Json.encodeToString(JsonObject.serializer(), obj)
    }

    private fun serializeRule(rule: SmartRule): JsonObject = buildJsonObject {
        put(
            rule.operator.key,
            buildJsonObject {
                when {
                    rule.operator.takesNoValue -> put(rule.field.key, true)
                    rule.operator.isRange -> put(
                        rule.field.key,
                        buildJsonArray {
                            add(numberPrimitive(rule.value))
                            add(numberPrimitive(rule.rangeEnd))
                        },
                    )
                    rule.field.type == SmartFieldType.Boolean -> {
                        put(rule.field.key, rule.value.equals("true", ignoreCase = true))
                    }
                    rule.field.type == SmartFieldType.Numeric || rule.operator.isRelativeDays -> {
                        put(rule.field.key, numberPrimitive(rule.value))
                    }
                    else -> put(rule.field.key, rule.value)
                }
            },
        )
    }

    private fun numberPrimitive(text: String): JsonPrimitive {
        val trimmed = text.trim()
        val asLong = trimmed.toLongOrNull()
        if (asLong != null) return JsonPrimitive(asLong)
        val asDouble = trimmed.toDoubleOrNull()
        if (asDouble != null) return JsonPrimitive(asDouble)
        return JsonPrimitive(0)
    }

    /** Returns an error string when [criteria] is invalid, or `null` when valid. */
    fun validate(criteria: SmartPlaylistCriteria): String? {
        if (criteria.rules.isEmpty()) return "Add at least one rule."
        criteria.rules.forEachIndexed { index, rule ->
            val n = index + 1
            if (rule.operator !in SmartOperator.forType(rule.field.type)) {
                return "Rule $n has an invalid operator for ${rule.field.label}."
            }
            when {
                rule.operator.takesNoValue -> Unit
                rule.operator.isRange -> {
                    val start = rule.value.trim().toDoubleOrNull()
                    val end = rule.rangeEnd.trim().toDoubleOrNull()
                    if (start == null || end == null) {
                        return "Rule $n requires two numbers."
                    }
                    if (start > end) {
                        return "Rule $n range start must not exceed range end."
                    }
                }
                rule.operator.isRelativeDays -> {
                    val days = rule.value.trim().toIntOrNull()
                    if (days == null || days <= 0) {
                        return "Rule $n requires a positive number of days."
                    }
                }
                rule.field.type == SmartFieldType.Numeric -> {
                    if (rule.value.trim().toDoubleOrNull() == null) {
                        return "Rule $n requires a valid number."
                    }
                }
                rule.field.type == SmartFieldType.Boolean -> {
                    if (rule.value != "true" && rule.value != "false") {
                        return "Rule $n requires true or false."
                    }
                }
                rule.field.type == SmartFieldType.Date -> {
                    if (rule.value.isBlank()) {
                        return "Rule $n requires a date value."
                    }
                }
                else -> {
                    if (rule.value.isEmpty()) {
                        return "Rule $n requires a value."
                    }
                }
            }
        }
        criteria.limit?.let {
            if (it <= 0) return "Limit must be a positive number."
        }
        criteria.limitPercent?.let {
            if (it !in 1..100) return "Limit percent must be between 1 and 100."
        }
        return null
    }

    /** Validates a raw Navidrome rules JSON string matching the Rust core validator. */
    fun validateRawJson(json: String): String? {
        val trimmed = json.trim()
        if (trimmed.isEmpty()) return "Rules JSON is empty."
        val root = runCatching { Json.parseToJsonElement(trimmed) }.getOrNull()
            ?: return "Invalid JSON syntax."
        return validateGroup(root as? JsonObject ?: return "Rules must be a JSON object.", isTopLevel = true)
    }

    private fun validateGroup(obj: JsonObject, isTopLevel: Boolean): String? {
        val hasAll = obj.containsKey("all")
        val hasAny = obj.containsKey("any")
        if (hasAll && hasAny) return "Rule group cannot contain both 'all' and 'any'."
        if (!hasAll && !hasAny) return "Rule group must contain either 'all' or 'any'."
        val key = if (hasAll) "all" else "any"
        val items = obj[key] as? JsonArray ?: return "'$key' must be a JSON array."
        if (items.isEmpty()) return "'$key' group must not be empty."
        for (item in items) {
            val err = validateCondition(item as? JsonObject ?: return "Each condition must be a JSON object.")
            if (err != null) return err
        }
        if (isTopLevel) {
            obj["order"]?.let { orderEl ->
                val valid = (orderEl as? JsonPrimitive)?.contentOrNull?.let { it == "asc" || it == "desc" } == true
                if (!valid) return "'order' must be 'asc' or 'desc'."
            }
            obj["limitPercent"]?.let { pctEl ->
                val valid = (pctEl as? JsonPrimitive)?.intOrNull?.let { it in 1..100 } == true
                if (!valid) return "'limitPercent' must be an integer between 1 and 100."
            }
        }
        return null
    }

    private fun validateCondition(obj: JsonObject): String? {
        if (obj.containsKey("all") || obj.containsKey("any")) {
            return validateGroup(obj, isTopLevel = false)
        }
        if (obj.size != 1) return "Each rule must contain exactly one operator."
        val (op, operand) = obj.entries.first()
        if (op !in ValidOperators) return "Unknown operator '$op'."
        val fields = operand as? JsonObject ?: return "Operator '$op' value must be a JSON object."
        if (fields.isEmpty()) return "Operator '$op' must specify a field."
        return null
    }
}
