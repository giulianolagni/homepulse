package com.giuliano.homepulse.shared

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SeverityLogicTest {

    @Test
    fun severityOrdering() {
        assertTrue(Severity.OK < Severity.WARNING)
        assertTrue(Severity.WARNING < Severity.CRITICAL)
        assertEquals(Severity.CRITICAL, listOf(Severity.OK, Severity.CRITICAL, Severity.WARNING).worst())
        assertEquals(Severity.OK, emptyList<Severity>().worst())
    }

    @Test
    fun formatting() {
        assertEquals("512 B/s", formatBytesPerSec(512.0))
        assertEquals("1.5 KB/s", formatBytesPerSec(1536.0))
        assertEquals("2.0 MB/s", formatBytesPerSec(2.0 * 1024 * 1024))
        assertEquals("5m", formatUptime(300))
        assertEquals("2h 5m", formatUptime(7500))
        assertEquals("1d 1h", formatUptime(90_000))
        assertEquals("48%", formatPercent(47.6))
        assertEquals("48°C", formatTemp(48.2))
        assertEquals("—", formatTemp(48.0, available = false))
        assertEquals("—", formatTemp(null))
    }

    @Test
    fun bitRateFormatting() {
        assertEquals("0 bit/s", formatBitsPerSec(0.0))
        assertEquals("0 bit/s", formatBitsPerSec(-5.0))
        assertEquals("999 bit/s", formatBitsPerSec(999.0))
        assertEquals("1.0 kbit/s", formatBitsPerSec(1_000.0))
        assertEquals("124.5 kbit/s", formatBitsPerSec(124_500.0))
        assertEquals("1.0 Mbit/s", formatBitsPerSec(1_000_000.0))
        assertEquals("2.5 Mbit/s", formatBitsPerSec(2_500_000.0))
        assertEquals("1.0 Gbit/s", formatBitsPerSec(1_000_000_000.0))
        assertEquals("1000.0 Gbit/s", formatBitsPerSec(1_000_000_000_000.0))
    }

    @Test
    fun heartbeatStaleness() {
        assertFalse(isHeartbeatStale(lastEpochSecs = 1000, nowEpochSecs = 1300))
        assertTrue(isHeartbeatStale(lastEpochSecs = 1000, nowEpochSecs = 1301))
        assertTrue(isHeartbeatStale(lastEpochSecs = 0, nowEpochSecs = 10))
        assertTrue(isHeartbeatStale(lastEpochSecs = 1000, nowEpochSecs = 1011, thresholdSecs = 10))
    }

    @Test
    fun onlyActiveUnsnoozedCriticalAlertsAreNotified() {
        val alerts = listOf(
            AlertItem(id = "notify", severity = Severity.CRITICAL),
            AlertItem(id = "expiredSnooze", severity = Severity.CRITICAL, snoozedUntilEpoch = 50),
            AlertItem(id = "snoozed", severity = Severity.CRITICAL, snoozedUntilEpoch = 200),
            AlertItem(id = "resolved", severity = Severity.CRITICAL, resolvedAtEpoch = 90),
            AlertItem(id = "warning", severity = Severity.WARNING),
        )

        assertEquals(
            listOf("notify", "expiredSnooze"),
            criticalAlertsToNotify(alerts, nowEpochSecs = 100).map { it.id },
        )
    }

    @Test
    fun complicationText() {
        val ok = WearSnapshotPayload(tempC = 48.0, tempAvailable = true, cpuPct = 12.0)
        val alerting = ok.copy(
            overallSeverity = Severity.CRITICAL,
            tempC = 78.0,
            activeAlerts = listOf(WearAlertSummary("a"), WearAlertSummary("b")),
        )

        assertEquals("--", complicationShortText(null))
        assertEquals("OK 48°", complicationShortText(ok))
        assertEquals("!2 78°", complicationShortText(alerting))
        assertEquals("OK 12%", complicationShortText(ok.copy(tempAvailable = false)))
        assertEquals("! 48°", complicationShortText(ok.copy(overallSeverity = Severity.WARNING)))
    }

    @Test
    fun complicationRange() {
        assertEquals(0f, complicationRangedValue(null), 0f)
        assertEquals(42f, complicationRangedValue(WearSnapshotPayload(cpuPct = 42.0)), 0f)
        assertEquals(100f, complicationRangedValue(WearSnapshotPayload(cpuPct = 140.0)), 0f)
    }
}
