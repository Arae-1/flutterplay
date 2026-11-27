// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

/** The format of new downloads. The names of [key] are the formats of the core (`OfflineQuality`). */
enum class DownloadFormat(val key: String) { Original(""), Mp3("mp3"), Opus("opus"), Aac("aac") }

/** The bit rates of a transcoded download in kbit/s (`OfflineQuality::allowed_bit_rates`). */
val DOWNLOAD_BIT_RATES = listOf(64, 96, 128, 192, 256, 320)

/** The bit rate that a format has when the user chooses it first (OFFLINE_DESIGN.md, section 4.4). */
const val DEFAULT_DOWNLOAD_BIT_RATE = 192

/** The quality key of the core: `original`, or the format and the bit rate such as `mp3@192`. */
fun downloadQualityKey(format: DownloadFormat, bitRate: Int): String =
    if (format == DownloadFormat.Original) "original" else "${format.key}@$bitRate"
