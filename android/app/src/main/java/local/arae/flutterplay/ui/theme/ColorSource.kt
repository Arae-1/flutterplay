// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import android.graphics.Bitmap

/** The three colour sources of the user (ANDROID_DESIGN.md, section 6). */
sealed interface ColorSource {
    /** The dynamic colours of the system. */
    data object Wallpaper : ColorSource

    /** A seed colour in the layout 0xAARRGGBB. */
    data class Seed(val argb: Int) : ColorSource

    /** The colours of the cover of the song that plays now. Null when no song plays or the song has no cover. */
    data class AlbumArt(val cover: CoverPixels?) : ColorSource
}

/**
 * A small cover image as RGBA bytes (4 bytes for each pixel, not premultiplied, row by row).
 * This class compares by identity, so a new object means a new cover.
 */
class CoverPixels(val rgba: ByteArray, val width: Int, val height: Int) {
    init {
        require(rgba.size == width * height * 4) { "The data does not fit the size." }
    }

    companion object {
        /** The side, in pixels, that a cover has for the colour calculation (the value of `SAMPLE_SIDE` in `flutterplay_theme`). */
        const val SAMPLE_SIDE = 128

        /** The pixels of [bitmap], scaled to [SAMPLE_SIDE] on both sides. */
        fun fromBitmap(bitmap: Bitmap): CoverPixels {
            val scaled = Bitmap.createScaledBitmap(bitmap, SAMPLE_SIDE, SAMPLE_SIDE, true)
            val argb = IntArray(SAMPLE_SIDE * SAMPLE_SIDE)
            scaled.getPixels(argb, 0, SAMPLE_SIDE, 0, 0, SAMPLE_SIDE, SAMPLE_SIDE)
            val rgba = ByteArray(argb.size * 4)
            argb.forEachIndexed { index, pixel ->
                rgba[index * 4] = (pixel shr 16).toByte()
                rgba[index * 4 + 1] = (pixel shr 8).toByte()
                rgba[index * 4 + 2] = pixel.toByte()
                rgba[index * 4 + 3] = (pixel ushr 24).toByte()
            }
            return CoverPixels(rgba, SAMPLE_SIDE, SAMPLE_SIDE)
        }
    }
}

/** The seed colours of the settings: six presets (the hues of the design mockup). The custom colour comes with milestone A7. */
object SeedPresets {
    val all: List<Int> = listOf(
        0xFF672EB8.toInt(),
        0xFFB82E5C.toInt(),
        0xFFB8572E.toInt(),
        0xFFB8952E.toInt(),
        0xFF2EB867.toInt(),
        0xFF2E7EB8.toInt(),
    )

    /** The seed colour at the start, and the colour of the scheme when no cover is available. */
    val default: Int = all.first()
}
