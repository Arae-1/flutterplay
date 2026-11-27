// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Test

class HistoryStatsTest {
    private val zone = ZoneId.of("UTC")

    @Test
    fun historyDayBucketClassifiesTodayYesterdayAndOlder() {
        val nowMs = LocalDate.of(2026, 5, 10).atTime(15, 0).atZone(zone).toInstant().toEpochMilli()
        val todayPlay = LocalDate.of(2026, 5, 10).atTime(9, 30).atZone(zone).toInstant().toEpochMilli()
        val yesterdayPlay = LocalDate.of(2026, 5, 9).atTime(23, 45).atZone(zone).toInstant().toEpochMilli()
        val olderPlay = LocalDate.of(2026, 5, 1).atTime(12, 0).atZone(zone).toInstant().toEpochMilli()

        assertEquals(
            LocalDate.of(2026, 5, 10) to HistoryDayBucket.TODAY,
            historyDayBucket(todayPlay, nowMs, zone),
        )
        assertEquals(
            LocalDate.of(2026, 5, 9) to HistoryDayBucket.YESTERDAY,
            historyDayBucket(yesterdayPlay, nowMs, zone),
        )
        assertEquals(
            LocalDate.of(2026, 5, 1) to HistoryDayBucket.OTHER,
            historyDayBucket(olderPlay, nowMs, zone),
        )
    }

    @Test
    fun formatHistoryTimeFormatsInRequestedLocale() {
        val ms = LocalDate.of(2026, 5, 10).atTime(14, 5).atZone(zone).toInstant().toEpochMilli()
        assertEquals("14:05", formatHistoryTime(ms, zone, Locale.UK))
    }

    @Test
    fun statsPeriodBoundsComputeLocalMidnight() {
        val nowMs = LocalDate.of(2026, 5, 10).atTime(18, 22).atZone(zone).toInstant().toEpochMilli()

        assertEquals(0L to 0L, statsPeriodBounds(StatsPeriod.ALL_TIME, nowMs, zone))

        val expected7Days = LocalDate.of(2026, 5, 4).atStartOfDay(zone).toInstant().toEpochMilli()
        assertEquals(expected7Days to 0L, statsPeriodBounds(StatsPeriod.LAST_7_DAYS, nowMs, zone))

        val expected30Days = LocalDate.of(2026, 4, 11).atStartOfDay(zone).toInstant().toEpochMilli()
        assertEquals(expected30Days to 0L, statsPeriodBounds(StatsPeriod.LAST_30_DAYS, nowMs, zone))

        val expected90Days = LocalDate.of(2026, 2, 10).atStartOfDay(zone).toInstant().toEpochMilli()
        assertEquals(expected90Days to 0L, statsPeriodBounds(StatsPeriod.LAST_90_DAYS, nowMs, zone))

        val expectedYear = LocalDate.of(2026, 1, 1).atStartOfDay(zone).toInstant().toEpochMilli()
        assertEquals(expectedYear to 0L, statsPeriodBounds(StatsPeriod.THIS_YEAR, nowMs, zone))
    }

    @Test
    fun formatListeningDurationFormatsMinutesAndHours() {
        assertEquals("0m", formatListeningDuration(0L))
        assertEquals("0m", formatListeningDuration(-500L))
        assertEquals("45m", formatListeningDuration(45 * 60_000L))
        assertEquals("1h 23m", formatListeningDuration(83 * 60_000L))
    }
}
