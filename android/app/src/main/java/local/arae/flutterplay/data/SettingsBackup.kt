// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import local.arae.flutterplay.core.SortOrder
import local.arae.flutterplay.core.SortScope
import local.arae.flutterplay.navigation.Tab
import local.arae.flutterplay.ui.home.HomeSection
import local.arae.flutterplay.ui.home.Tile
import local.arae.flutterplay.ui.theme.ThemeMode

/** Result of parsing and validating an [AppSettings] JSON backup. */
sealed interface SettingsRestoreResult {
    data class Success(val settings: AppSettings) : SettingsRestoreResult
    data class Error(val reason: SettingsRestoreError) : SettingsRestoreResult
}

/** Reasons why a settings backup JSON cannot be restored. */
enum class SettingsRestoreError {
    InvalidJson,
    UnsupportedVersion,
    MissingSettings,
}

private const val BACKUP_VERSION = 1

/**
 * Serializes [AppSettings] to a versioned JSON backup string.
 */
fun AppSettings.toBackupJson(): String = buildString {
    append("{\n")
    append("  \"version\": ").append(BACKUP_VERSION).append(",\n")
    append("  \"settings\": {\n")
    val entries = listOf<Pair<String, String>>(
        "themeMode" to jsonString(themeMode.name),
        "pureBlack" to pureBlack.toString(),
        "colorSource" to jsonString(colorSource.name),
        "seedArgb" to seedArgb.toString(),
        "tabs" to encodeChoicesJson(tabs),
        "homeColumns" to homeColumns.toString(),
        "homeTiles" to encodeChoicesJson(homeTiles),
        "homeSections" to encodeChoicesJson(homeSections),
        "progressFill" to progressFill.toString(),
        "chips" to encodeObject(
            "format" to chips.format.toString(),
            "output" to chips.output.toString(),
            "speed" to chips.speed.toString(),
            "sleep" to chips.sleep.toString(),
        ),
        "wifi" to encodeQualityJson(wifi),
        "mobile" to encodeQualityJson(mobile),
        "cacheLimitMib" to cacheLimitMib.toString(),
        "audioCacheLimitMib" to audioCacheLimitMib.toString(),
        "offlineProbeIntervalSeconds" to offlineProbeIntervalSeconds.toString(),
        "downloadWifiOnly" to downloadWifiOnly.toString(),
        "downloadLimitGib" to downloadLimitGib.toString(),
        "downloadFormat" to jsonString(downloadFormat.name),
        "downloadBitRate" to downloadBitRate.toString(),
        "manualOffline" to manualOffline.toString(),
        "replayGain" to encodeObject(
            "mode" to jsonString(replayGain.mode.name),
            "preampDb" to replayGain.preampDb.toString(),
            "fallbackDb" to replayGain.fallbackDb.toString(),
            "preventClipping" to replayGain.preventClipping.toString(),
        ),
        "lookupOnLrclib" to lookupOnLrclib.toString(),
        "scrobbleEnabled" to scrobbleEnabled.toString(),
        "privateMode" to privateMode.toString(),
        "playModes" to encodeObject(
            "shuffleStyle" to jsonString(playModes.shuffleStyle.name),
            "repeatCount" to playModes.repeatCount.toString(),
            "autoContinue" to playModes.autoContinue.toString(),
            "pitchCorrection" to playModes.pitchCorrection.toString(),
        ),
        "crossfadeSeconds" to crossfadeSeconds.toString(),
        "equalizer" to encodeObject(
            "enabled" to equalizer.enabled.toString(),
            "autoHeadroom" to equalizer.autoHeadroom.toString(),
            "preampDb" to equalizer.preampDb.toString(),
            "gainsDb" to "[${equalizer.gainsDb.joinToString(",")}]",
        ),
        "equalizerUserPresets" to encodeUserPresetsJson(equalizerUserPresets),
        "showArtistInfo" to showArtistInfo.toString(),
        "showArtistImages" to showArtistImages.toString(),
        "queueClockTimes" to queueClockTimes.toString(),
        "restoreQueue" to restoreQueue.toString(),
        "queueWriteIntervalSeconds" to queueWriteIntervalSeconds.toString(),
        "notificationAction" to jsonString(notificationAction.name),
        "sortOrders" to encodeSortOrdersJson(sortOrders),
        "visualiser" to encodeVisualiserJson(visualiser),
    )
    entries.forEachIndexed { index, (key, rawValue) ->
        append("    ").append(jsonString(key)).append(": ").append(rawValue)
        if (index < entries.lastIndex) append(',')
        append('\n')
    }
    append("  }\n")
    append('}')
}

/**
 * Parses and validates a settings backup JSON string, returning [SettingsRestoreResult.Success]
 * or a structured [SettingsRestoreError].
 */
fun parseSettingsBackup(json: String): SettingsRestoreResult {
    val root = runCatching { JsonReader(json).parseValue() }.getOrNull() as? Map<*, *>
        ?: return SettingsRestoreResult.Error(SettingsRestoreError.InvalidJson)

    val version = (root["version"] as? Number)?.toInt()
        ?: return SettingsRestoreResult.Error(SettingsRestoreError.UnsupportedVersion)
    if (version != BACKUP_VERSION) {
        return SettingsRestoreResult.Error(SettingsRestoreError.UnsupportedVersion)
    }

    val obj = root["settings"] as? Map<*, *>
        ?: return SettingsRestoreResult.Error(SettingsRestoreError.MissingSettings)

    val defaults = AppSettings()
    val chipsObj = obj["chips"] as? Map<*, *>
    val wifiObj = obj["wifi"] as? Map<*, *>
    val mobileObj = obj["mobile"] as? Map<*, *>
    val rgObj = obj["replayGain"] as? Map<*, *>
    val pmObj = obj["playModes"] as? Map<*, *>
    val eqObj = obj["equalizer"] as? Map<*, *>
    val visObj = obj["visualiser"] as? Map<*, *>

    val settings = AppSettings(
        themeMode = obj.enumOrDefault("themeMode", defaults.themeMode),
        pureBlack = obj.boolOrDefault("pureBlack", defaults.pureBlack),
        colorSource = obj.enumOrDefault("colorSource", defaults.colorSource),
        seedArgb = obj.intOrDefault("seedArgb", defaults.seedArgb),
        tabs = decodeTabChoices(obj["tabs"], defaults.tabs),
        homeColumns = obj.intOrNull("homeColumns")?.takeIf { it in AppSettings.COLUMN_CHOICES } ?: defaults.homeColumns,
        homeTiles = decodeChoicesJson(obj["homeTiles"], defaults.homeTiles),
        homeSections = decodeChoicesJson(obj["homeSections"], defaults.homeSections),
        progressFill = obj.boolOrDefault("progressFill", defaults.progressFill),
        chips = ChipSettings(
            format = chipsObj?.boolOrDefault("format", defaults.chips.format) ?: defaults.chips.format,
            output = chipsObj?.boolOrDefault("output", defaults.chips.output) ?: defaults.chips.output,
            speed = chipsObj?.boolOrDefault("speed", defaults.chips.speed) ?: defaults.chips.speed,
            sleep = chipsObj?.boolOrDefault("sleep", defaults.chips.sleep) ?: defaults.chips.sleep,
        ),
        wifi = decodeQualityJson(wifiObj, defaults.wifi),
        mobile = decodeQualityJson(mobileObj, defaults.mobile),
        cacheLimitMib = obj.intOrNull("cacheLimitMib")?.takeIf { it in AppSettings.CACHE_CHOICES_MIB }
            ?: defaults.cacheLimitMib,
        audioCacheLimitMib = obj.intOrNull("audioCacheLimitMib")?.takeIf { it in AppSettings.AUDIO_CACHE_CHOICES_MIB }
            ?: defaults.audioCacheLimitMib,
        offlineProbeIntervalSeconds = obj.intOrNull("offlineProbeIntervalSeconds")
            ?.takeIf { it in AppSettings.OFFLINE_PROBE_INTERVAL_CHOICES }
            ?: defaults.offlineProbeIntervalSeconds,
        downloadWifiOnly = obj.boolOrDefault("downloadWifiOnly", defaults.downloadWifiOnly),
        downloadLimitGib = obj.intOrNull("downloadLimitGib")?.takeIf { it >= 0 } ?: defaults.downloadLimitGib,
        downloadFormat = obj.enumOrDefault("downloadFormat", defaults.downloadFormat),
        downloadBitRate = obj.intOrNull("downloadBitRate")?.takeIf { it in DOWNLOAD_BIT_RATES }
            ?: defaults.downloadBitRate,
        manualOffline = obj.boolOrDefault("manualOffline", defaults.manualOffline),
        replayGain = ReplayGainSettings(
            mode = rgObj?.enumOrDefault("mode", defaults.replayGain.mode) ?: defaults.replayGain.mode,
            preampDb = rgObj?.floatOrNull("preampDb")?.let(ReplayGainSettings::limited) ?: defaults.replayGain.preampDb,
            fallbackDb = rgObj?.floatOrNull("fallbackDb")?.let(ReplayGainSettings::limited)
                ?: defaults.replayGain.fallbackDb,
            preventClipping = rgObj?.boolOrDefault("preventClipping", defaults.replayGain.preventClipping)
                ?: defaults.replayGain.preventClipping,
        ),
        lookupOnLrclib = obj.boolOrDefault("lookupOnLrclib", defaults.lookupOnLrclib),
        scrobbleEnabled = obj.boolOrDefault("scrobbleEnabled", defaults.scrobbleEnabled),
        privateMode = obj.boolOrDefault("privateMode", defaults.privateMode),
        playModes = PlayModeSettings(
            shuffleStyle = pmObj?.enumOrDefault("shuffleStyle", defaults.playModes.shuffleStyle)
                ?: defaults.playModes.shuffleStyle,
            repeatCount = pmObj?.intOrNull("repeatCount")?.takeIf { it in PlayModeSettings.REPEAT_COUNTS }
                ?: defaults.playModes.repeatCount,
            autoContinue = pmObj?.boolOrDefault("autoContinue", defaults.playModes.autoContinue)
                ?: defaults.playModes.autoContinue,
            pitchCorrection = pmObj?.boolOrDefault("pitchCorrection", defaults.playModes.pitchCorrection)
                ?: defaults.playModes.pitchCorrection,
        ),
        crossfadeSeconds = (obj.intOrNull("crossfadeSeconds") ?: defaults.crossfadeSeconds)
            .coerceIn(0, EqualizerSettings.MAX_CROSSFADE_SECONDS),
        equalizer = EqualizerSettings(
            enabled = eqObj?.boolOrDefault("enabled", defaults.equalizer.enabled) ?: defaults.equalizer.enabled,
            autoHeadroom = eqObj?.boolOrDefault("autoHeadroom", defaults.equalizer.autoHeadroom)
                ?: defaults.equalizer.autoHeadroom,
            preampDb = eqObj?.floatOrNull("preampDb")?.let(EqualizerSettings::limited) ?: defaults.equalizer.preampDb,
            gainsDb = decodeGainsJson(eqObj?.get("gainsDb")),
        ),
        equalizerUserPresets = decodeUserPresetsJson(obj["equalizerUserPresets"]),
        showArtistInfo = obj.boolOrDefault("showArtistInfo", defaults.showArtistInfo),
        showArtistImages = obj.boolOrDefault("showArtistImages", defaults.showArtistImages),
        queueClockTimes = obj.boolOrDefault("queueClockTimes", defaults.queueClockTimes),
        restoreQueue = obj.boolOrDefault("restoreQueue", defaults.restoreQueue),
        queueWriteIntervalSeconds = obj.intOrNull("queueWriteIntervalSeconds")
            ?.takeIf { it in AppSettings.QUEUE_WRITE_INTERVAL_CHOICES }
            ?: defaults.queueWriteIntervalSeconds,
        notificationAction = obj.enumOrDefault("notificationAction", defaults.notificationAction),
        sortOrders = decodeSortOrdersJson(obj["sortOrders"]),
        visualiser = decodeVisualiserJson(visObj, defaults.visualiser),
    )
    return SettingsRestoreResult.Success(settings)
}

private fun encodeObject(vararg fields: Pair<String, String>): String =
    fields.joinToString(prefix = "{", postfix = "}") { (k, v) -> "${jsonString(k)}:$v" }

private fun <T : Enum<T>> encodeChoicesJson(choices: List<Choice<T>>): String =
    choices.joinToString(prefix = "[", postfix = "]") {
        encodeObject("item" to jsonString(it.item.name), "on" to it.on.toString())
    }

private fun encodeQualityJson(quality: StreamQuality): String =
    encodeObject("maxBitRate" to quality.maxBitRate.toString(), "format" to jsonString(quality.format.name))

private fun encodeUserPresetsJson(presets: List<EqualizerUserPreset>): String =
    presets.joinToString(prefix = "[", postfix = "]") { preset ->
        encodeObject(
            "id" to jsonString(preset.id),
            "name" to jsonString(preset.name),
            "preampDb" to preset.preampDb.toString(),
            "gainsDb" to "[${preset.gainsDb.joinToString(",")}]",
        )
    }

private fun encodeSortOrdersJson(orders: Map<SortScope, SortOrder>): String =
    orders.entries.joinToString(prefix = "{", postfix = "}") { (scope, order) ->
        "${jsonString(scope.name)}:${
            encodeObject("field" to jsonString(order.field), "descending" to order.descending.toString())
        }"
    }

private fun decodeTabChoices(raw: Any?, defaults: List<Choice<Tab>>): List<Choice<Tab>> {
    val decoded = decodeChoicesJson(raw, defaults)
    val onCount = decoded.count { it.on }
    return if (onCount in AppSettings.MIN_BAR_TABS..AppSettings.MAX_BAR_TABS) decoded else defaults
}

private inline fun <reified T : Enum<T>> decodeChoicesJson(raw: Any?, defaults: List<Choice<T>>): List<Choice<T>> {
    val list = raw as? List<*> ?: return defaults
    val byName = defaults.associateBy { it.item.name }
    val read = list.mapNotNull { entry ->
        val map = entry as? Map<*, *> ?: return@mapNotNull null
        val name = map["item"] as? String ?: return@mapNotNull null
        val default = byName[name] ?: return@mapNotNull null
        val on = map["on"] as? Boolean ?: default.on
        Choice(default.item, on)
    }.distinctBy { it.item }
    return read + defaults.filter { default -> read.none { it.item == default.item } }
}

private fun decodeQualityJson(raw: Map<*, *>?, default: StreamQuality): StreamQuality {
    if (raw == null) return default
    return StreamQuality(
        maxBitRate = raw.intOrNull("maxBitRate")?.takeIf { it in AppSettings.BIT_RATE_CHOICES } ?: default.maxBitRate,
        format = raw.enumOrDefault("format", default.format),
    )
}

private fun decodeGainsJson(raw: Any?): List<Float> {
    val list = raw as? List<*> ?: return List(EqualizerSettings.BANDS) { 0f }
    return List(EqualizerSettings.BANDS) { index ->
        (list.getOrNull(index) as? Number)?.toFloat()?.let(EqualizerSettings::limited) ?: 0f
    }
}

private fun decodeUserPresetsJson(raw: Any?): List<EqualizerUserPreset> {
    val list = raw as? List<*> ?: return emptyList()
    return list.mapNotNull { entry ->
        val map = entry as? Map<*, *> ?: return@mapNotNull null
        val id = (map["id"] as? String)?.takeIf { it.startsWith("user:") } ?: return@mapNotNull null
        val name = (map["name"] as? String)?.trim()?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        val preamp = map.floatOrNull("preampDb")?.let(EqualizerSettings::limited) ?: 0f
        val gains = decodeGainsJson(map["gainsDb"])
        EqualizerUserPreset(id = id, name = name, preampDb = preamp, gainsDb = gains)
    }
}

private fun decodeSortOrdersJson(raw: Any?): Map<SortScope, SortOrder> {
    val map = raw as? Map<*, *> ?: return emptyMap()
    val result = mutableMapOf<SortScope, SortOrder>()
    for ((k, v) in map) {
        val scopeName = k as? String ?: continue
        val scope = SortScope.entries.firstOrNull { it.name == scopeName } ?: continue
        val orderMap = v as? Map<*, *> ?: continue
        val field = (orderMap["field"] as? String)?.trim()?.takeIf { it.isNotEmpty() } ?: continue
        val descending = orderMap["descending"] as? Boolean ?: false
        result[scope] = SortOrder(field = field, descending = descending)
    }
    return result
}

private fun encodeVisualiserJson(v: VisualiserSettings): String = encodeObject(
    "enabled" to v.enabled.toString(),
    "style" to jsonString(v.style.name),
    "coverPlacement" to jsonString(v.coverPlacement.name),
    "showInSheetBackdrop" to v.showInSheetBackdrop.toString(),
    "showInStrip" to v.showInStrip.toString(),
    "showInMiniPlayer" to v.showInMiniPlayer.toString(),
    "backdropOpacity" to v.backdropOpacity.toString(),
    "barCount" to v.barCount.toString(),
    "barGap" to v.barGap.toString(),
    "cornerRadius" to v.cornerRadius.toString(),
    "peakHold" to v.peakHold.toString(),
    "peakHoldMs" to v.peakHoldMs.toString(),
    "peakFallSpeed" to v.peakFallSpeed.toString(),
    "symmetry" to jsonString(v.symmetry.name),
    "idleStyle" to jsonString(v.idleStyle.name),
    "waveformSmooth" to v.waveformSmooth.toString(),
    "glow" to v.glow.toString(),
    "opacity" to v.opacity.toString(),
    "stripHeightDp" to v.stripHeightDp.toString(),
    "colourMode" to jsonString(v.colourMode.name),
    "gradientMode" to jsonString(v.gradientMode.name),
    "customColourArgb" to v.customColourArgb.toString(),
    "midColourArgb" to v.midColourArgb.toString(),
    "secondColourArgb" to v.secondColourArgb.toString(),
    "useThreeStop" to v.useThreeStop.toString(),
    "verticalFade" to v.verticalFade.toString(),
    "enforceContrast" to v.enforceContrast.toString(),
    "sensitivityDb" to v.sensitivityDb.toString(),
    "frequencyTiltDb" to v.frequencyTiltDb.toString(),
    "attackMs" to v.attackMs.toString(),
    "releaseMs" to v.releaseMs.toString(),
    "syncOffsetMs" to v.syncOffsetMs.toString(),
    "highRefresh" to v.highRefresh.toString(),
    "customPresets" to encodeVisualiserPresetsJson(v.customPresets),
)

private fun decodeVisualiserJson(raw: Map<*, *>?, defaults: VisualiserSettings): VisualiserSettings {
    if (raw == null) return defaults
    val legacyGradient = raw["gradient"] as? Boolean
    val gradientMode = if (raw.containsKey("gradientMode")) {
        raw.enumOrDefault("gradientMode", defaults.gradientMode)
    } else if (legacyGradient != null) {
        if (legacyGradient) VisualiserGradientMode.Vertical else VisualiserGradientMode.None
    } else {
        defaults.gradientMode
    }
    return VisualiserSettings(
        enabled = raw.boolOrDefault("enabled", defaults.enabled),
        style = raw.enumOrDefault("style", defaults.style),
        coverPlacement = raw.enumOrDefault("coverPlacement", defaults.coverPlacement),
        showInSheetBackdrop = raw.boolOrDefault("showInSheetBackdrop", defaults.showInSheetBackdrop),
        showInStrip = raw.boolOrDefault("showInStrip", defaults.showInStrip),
        showInMiniPlayer = raw.boolOrDefault("showInMiniPlayer", defaults.showInMiniPlayer),
        backdropOpacity = raw.floatOrNull("backdropOpacity")?.let(VisualiserSettings::limitedBackdropOpacity)
            ?: defaults.backdropOpacity,
        barCount = raw.intOrNull("barCount")?.let(VisualiserSettings::limitedBarCount) ?: defaults.barCount,
        barGap = raw.floatOrNull("barGap")?.let(VisualiserSettings::limitedBarGap) ?: defaults.barGap,
        cornerRadius = raw.floatOrNull("cornerRadius")?.let(VisualiserSettings::limitedCornerRadius)
            ?: defaults.cornerRadius,
        peakHold = raw.boolOrDefault("peakHold", defaults.peakHold),
        peakHoldMs = raw.intOrNull("peakHoldMs")?.let(VisualiserSettings::limitedPeakHoldMs) ?: defaults.peakHoldMs,
        peakFallSpeed = raw.floatOrNull("peakFallSpeed")?.let(VisualiserSettings::limitedPeakFallSpeed)
            ?: defaults.peakFallSpeed,
        symmetry = raw.enumOrDefault("symmetry", defaults.symmetry),
        idleStyle = raw.enumOrDefault("idleStyle", defaults.idleStyle),
        waveformSmooth = raw.boolOrDefault("waveformSmooth", defaults.waveformSmooth),
        glow = raw.boolOrDefault("glow", defaults.glow),
        opacity = raw.floatOrNull("opacity")?.let(VisualiserSettings::limitedOpacity) ?: defaults.opacity,
        stripHeightDp = raw.intOrNull("stripHeightDp")?.let(VisualiserSettings::limitedStripHeightDp)
            ?: defaults.stripHeightDp,
        colourMode = raw.enumOrDefault("colourMode", defaults.colourMode),
        gradientMode = gradientMode,
        customColourArgb = raw.intOrDefault("customColourArgb", defaults.customColourArgb),
        midColourArgb = raw.intOrDefault("midColourArgb", defaults.midColourArgb),
        secondColourArgb = raw.intOrDefault("secondColourArgb", defaults.secondColourArgb),
        useThreeStop = raw.boolOrDefault("useThreeStop", defaults.useThreeStop),
        verticalFade = raw.boolOrDefault("verticalFade", defaults.verticalFade),
        enforceContrast = raw.boolOrDefault("enforceContrast", defaults.enforceContrast),
        sensitivityDb = raw.floatOrNull("sensitivityDb")?.let(VisualiserSettings::limitedSensitivity)
            ?: defaults.sensitivityDb,
        frequencyTiltDb = raw.floatOrNull("frequencyTiltDb")?.let(VisualiserSettings::limitedFrequencyTilt)
            ?: defaults.frequencyTiltDb,
        attackMs = raw.intOrNull("attackMs")?.let(VisualiserSettings::limitedAttackMs) ?: defaults.attackMs,
        releaseMs = raw.intOrNull("releaseMs")?.let(VisualiserSettings::limitedReleaseMs) ?: defaults.releaseMs,
        syncOffsetMs = raw.intOrNull("syncOffsetMs")?.let(VisualiserSettings::limitedSyncOffsetMs)
            ?: defaults.syncOffsetMs,
        highRefresh = raw.boolOrDefault("highRefresh", defaults.highRefresh),
        customPresets = decodeVisualiserPresetsJson(raw["customPresets"]),
    )
}

internal fun encodeVisualiserPresetsJson(presets: List<VisualiserPreset>): String =
    presets.joinToString(prefix = "[", postfix = "]") { p ->
        encodeObject(
            "id" to jsonString(p.id),
            "name" to jsonString(p.name),
            "style" to jsonString(p.style.name),
            "barCount" to p.barCount.toString(),
            "barGap" to p.barGap.toString(),
            "cornerRadius" to p.cornerRadius.toString(),
            "peakHold" to p.peakHold.toString(),
            "peakHoldMs" to p.peakHoldMs.toString(),
            "peakFallSpeed" to p.peakFallSpeed.toString(),
            "symmetry" to jsonString(p.symmetry.name),
            "idleStyle" to jsonString(p.idleStyle.name),
            "waveformSmooth" to p.waveformSmooth.toString(),
            "glow" to p.glow.toString(),
            "opacity" to p.opacity.toString(),
            "colourMode" to jsonString(p.colourMode.name),
            "gradientMode" to jsonString(p.gradientMode.name),
            "customColourArgb" to p.customColourArgb.toString(),
            "midColourArgb" to p.midColourArgb.toString(),
            "secondColourArgb" to p.secondColourArgb.toString(),
            "useThreeStop" to p.useThreeStop.toString(),
            "verticalFade" to p.verticalFade.toString(),
            "enforceContrast" to p.enforceContrast.toString(),
            "sensitivityDb" to p.sensitivityDb.toString(),
            "frequencyTiltDb" to p.frequencyTiltDb.toString(),
            "attackMs" to p.attackMs.toString(),
            "releaseMs" to p.releaseMs.toString(),
        )
    }

internal fun decodeVisualiserPresetsJsonString(json: String?): List<VisualiserPreset> {
    if (json.isNullOrBlank()) return emptyList()
    val parsed = runCatching { JsonReader(json).parseValue() }.getOrNull() ?: return emptyList()
    return decodeVisualiserPresetsJson(parsed)
}

private fun decodeVisualiserPresetsJson(raw: Any?): List<VisualiserPreset> {
    val list = raw as? List<*> ?: return emptyList()
    val defaults = VisualiserSettings()
    return list.mapNotNull { entry ->
        val map = entry as? Map<*, *> ?: return@mapNotNull null
        val id = (map["id"] as? String)?.takeIf { it.startsWith(VisualiserPreset.USER_ID_PREFIX) }
            ?: return@mapNotNull null
        val name = (map["name"] as? String)?.trim()?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        VisualiserPreset(
            id = id,
            name = name,
            builtIn = false,
            style = map.enumOrDefault("style", defaults.style),
            barCount = map.intOrNull("barCount")?.let(VisualiserSettings::limitedBarCount) ?: defaults.barCount,
            barGap = map.floatOrNull("barGap")?.let(VisualiserSettings::limitedBarGap) ?: defaults.barGap,
            cornerRadius = map.floatOrNull("cornerRadius")?.let(VisualiserSettings::limitedCornerRadius)
                ?: defaults.cornerRadius,
            peakHold = map.boolOrDefault("peakHold", defaults.peakHold),
            peakHoldMs = map.intOrNull("peakHoldMs")?.let(VisualiserSettings::limitedPeakHoldMs) ?: defaults.peakHoldMs,
            peakFallSpeed = map.floatOrNull("peakFallSpeed")?.let(VisualiserSettings::limitedPeakFallSpeed)
                ?: defaults.peakFallSpeed,
            symmetry = map.enumOrDefault("symmetry", defaults.symmetry),
            idleStyle = map.enumOrDefault("idleStyle", defaults.idleStyle),
            waveformSmooth = map.boolOrDefault("waveformSmooth", defaults.waveformSmooth),
            glow = map.boolOrDefault("glow", defaults.glow),
            opacity = map.floatOrNull("opacity")?.let(VisualiserSettings::limitedOpacity) ?: defaults.opacity,
            colourMode = map.enumOrDefault("colourMode", defaults.colourMode),
            gradientMode = map.enumOrDefault("gradientMode", defaults.gradientMode),
            customColourArgb = map.intOrDefault("customColourArgb", defaults.customColourArgb),
            midColourArgb = map.intOrDefault("midColourArgb", defaults.midColourArgb),
            secondColourArgb = map.intOrDefault("secondColourArgb", defaults.secondColourArgb),
            useThreeStop = map.boolOrDefault("useThreeStop", defaults.useThreeStop),
            verticalFade = map.boolOrDefault("verticalFade", defaults.verticalFade),
            enforceContrast = map.boolOrDefault("enforceContrast", defaults.enforceContrast),
            sensitivityDb = map.floatOrNull("sensitivityDb")?.let(VisualiserSettings::limitedSensitivity)
                ?: defaults.sensitivityDb,
            frequencyTiltDb = map.floatOrNull("frequencyTiltDb")?.let(VisualiserSettings::limitedFrequencyTilt)
                ?: defaults.frequencyTiltDb,
            attackMs = map.intOrNull("attackMs")?.let(VisualiserSettings::limitedAttackMs) ?: defaults.attackMs,
            releaseMs = map.intOrNull("releaseMs")?.let(VisualiserSettings::limitedReleaseMs) ?: defaults.releaseMs,
        )
    }
}

private inline fun <reified E : Enum<E>> Map<*, *>.enumOrDefault(key: String, default: E): E {
    val name = this[key] as? String ?: return default
    return enumValues<E>().firstOrNull { it.name == name } ?: default
}

private fun Map<*, *>.boolOrDefault(key: String, default: Boolean): Boolean =
    (this[key] as? Boolean) ?: default

private fun Map<*, *>.intOrNull(key: String): Int? =
    (this[key] as? Number)?.toInt()

private fun Map<*, *>.intOrDefault(key: String, default: Int): Int =
    intOrNull(key) ?: default

private fun Map<*, *>.floatOrNull(key: String): Float? =
    (this[key] as? Number)?.toFloat()

private fun jsonString(value: String): String = buildString {
    append('"')
    for (ch in value) {
        when (ch) {
            '"' -> append("\\\"")
            '\\' -> append("\\\\")
            '\b' -> append("\\b")
            '\u000C' -> append("\\f")
            '\n' -> append("\\n")
            '\r' -> append("\\r")
            '\t' -> append("\\t")
            else -> if (ch.code < 0x20) {
                append("\\u").append(ch.code.toString(16).padStart(4, '0'))
            } else {
                append(ch)
            }
        }
    }
    append('"')
}

/**
 * Minimal RFC 8259 JSON parser so settings backup/restore works without Android framework stubs
 * or extra runtime dependencies.
 */
private class JsonReader(private val input: String) {
    private var pos = 0

    fun parseValue(): Any? {
        skipWhitespace()
        val value = readValue()
        skipWhitespace()
        if (pos != input.length) error("Trailing characters at $pos")
        return value
    }

    private fun readValue(): Any? {
        skipWhitespace()
        if (pos >= input.length) error("Unexpected end of JSON")
        return when (val ch = input[pos]) {
            '{' -> readObject()
            '[' -> readArray()
            '"' -> readString()
            't' -> readLiteral("true", true)
            'f' -> readLiteral("false", false)
            'n' -> readLiteral("null", null)
            '-', in '0'..'9' -> readNumber()
            else -> error("Unexpected character '$ch' at $pos")
        }
    }

    private fun readObject(): Map<String, Any?> {
        pos++ // '{'
        skipWhitespace()
        val result = LinkedHashMap<String, Any?>()
        if (peek() == '}') {
            pos++
            return result
        }
        while (true) {
            skipWhitespace()
            if (peek() != '"') error("Expected string key at $pos")
            val key = readString()
            skipWhitespace()
            expect(':')
            val value = readValue()
            result[key] = value
            skipWhitespace()
            when (peek()) {
                ',' -> pos++
                '}' -> {
                    pos++
                    return result
                }
                else -> error("Expected ',' or '}' at $pos")
            }
        }
    }

    private fun readArray(): List<Any?> {
        pos++ // '['
        skipWhitespace()
        val result = ArrayList<Any?>()
        if (peek() == ']') {
            pos++
            return result
        }
        while (true) {
            result.add(readValue())
            skipWhitespace()
            when (peek()) {
                ',' -> pos++
                ']' -> {
                    pos++
                    return result
                }
                else -> error("Expected ',' or ']' at $pos")
            }
        }
    }

    private fun readString(): String {
        expect('"')
        val out = StringBuilder()
        while (pos < input.length) {
            val ch = input[pos++]
            when (ch) {
                '"' -> return out.toString()
                '\\' -> {
                    if (pos >= input.length) error("Unterminated escape")
                    when (val esc = input[pos++]) {
                        '"', '\\', '/' -> out.append(esc)
                        'b' -> out.append('\b')
                        'f' -> out.append('\u000C')
                        'n' -> out.append('\n')
                        'r' -> out.append('\r')
                        't' -> out.append('\t')
                        'u' -> {
                            if (pos + 4 > input.length) error("Invalid unicode escape")
                            val code = input.substring(pos, pos + 4).toInt(16)
                            out.append(code.toChar())
                            pos += 4
                        }
                        else -> error("Invalid escape '\\$esc'")
                    }
                }
                else -> {
                    if (ch.code < 0x20) error("Unescaped control character")
                    out.append(ch)
                }
            }
        }
        error("Unterminated string")
    }

    private fun readNumber(): Number {
        val start = pos
        if (input[pos] == '-') pos++
        while (pos < input.length && input[pos] in '0'..'9') pos++
        var isFloat = false
        if (pos < input.length && input[pos] == '.') {
            isFloat = true
            pos++
            if (pos >= input.length || input[pos] !in '0'..'9') error("Invalid fraction at $pos")
            while (pos < input.length && input[pos] in '0'..'9') pos++
        }
        if (pos < input.length && (input[pos] == 'e' || input[pos] == 'E')) {
            isFloat = true
            pos++
            if (pos < input.length && (input[pos] == '+' || input[pos] == '-')) pos++
            if (pos >= input.length || input[pos] !in '0'..'9') error("Invalid exponent at $pos")
            while (pos < input.length && input[pos] in '0'..'9') pos++
        }
        val raw = input.substring(start, pos)
        return if (isFloat) raw.toDouble() else raw.toLongOrNull() ?: raw.toDouble()
    }

    private fun readLiteral(literal: String, value: Any?): Any? {
        if (!input.startsWith(literal, pos)) error("Expected '$literal' at $pos")
        pos += literal.length
        return value
    }

    private fun skipWhitespace() {
        while (pos < input.length && input[pos] in " \t\r\n") pos++
    }

    private fun peek(): Char? = input.getOrNull(pos)

    private fun expect(ch: Char) {
        if (pos >= input.length || input[pos] != ch) error("Expected '$ch' at $pos")
        pos++
    }
}
