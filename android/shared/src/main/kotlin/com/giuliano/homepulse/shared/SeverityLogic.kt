package com.giuliano.homepulse.shared

import java.util.Locale
import kotlin.math.roundToInt

/** Heartbeat age after which the server is considered unreachable. */
const val HEARTBEAT_STALE_SECS: Long = 300

/** Snooze durations accepted by the agent. */
val SNOOZE_DURATIONS: List<String> = listOf("15m", "1h", "8h")

/** History windows accepted by the agent. */
val HISTORY_WINDOWS: List<String> = listOf("1h", "24h", "7d")

private const val NO_VALUE = "—"

/** The most severe entry, or [Severity.OK] for an empty collection. */
fun Iterable<Severity>.worst(): Severity = maxOrNull() ?: Severity.OK

fun AlertItem.isSnoozed(nowEpochSecs: Long): Boolean =
    (snoozedUntilEpoch ?: 0L) > nowEpochSecs

/** Unresolved, non-snoozed critical alerts, which deserve a phone notification. */
fun criticalAlertsToNotify(alerts: List<AlertItem>, nowEpochSecs: Long): List<AlertItem> =
    alerts.filter {
        it.severity == Severity.CRITICAL && it.resolvedAtEpoch == null && !it.isSnoozed(nowEpochSecs)
    }

fun formatBytesPerSec(bytesPerSec: Double): String {
    val units = listOf("B/s", "KB/s", "MB/s", "GB/s")
    var value = bytesPerSec.coerceAtLeast(0.0)
    var unit = 0
    while (value >= 1024 && unit < units.lastIndex) {
        value /= 1024
        unit++
    }
    return if (unit == 0) {
        "${value.roundToInt()} ${units[unit]}"
    } else {
        String.format(Locale.US, "%.1f %s", value, units[unit])
    }
}

/** Bit rate in base 1000, matching `bitRate()` in `agent/web/app.js`. */
fun formatBitsPerSec(bitsPerSec: Double): String {
    val units = listOf("bit/s", "kbit/s", "Mbit/s", "Gbit/s")
    var value = bitsPerSec.coerceAtLeast(0.0)
    var unit = 0
    while (value >= 1000 && unit < units.lastIndex) {
        value /= 1000
        unit++
    }
    return if (unit == 0) {
        "${value.roundToInt()} ${units[unit]}"
    } else {
        String.format(Locale.US, "%.1f %s", value, units[unit])
    }
}

fun formatUptime(uptimeSecs: Long): String {
    val total = uptimeSecs.coerceAtLeast(0)
    val days = total / 86_400
    val hours = total % 86_400 / 3_600
    val minutes = total % 3_600 / 60
    return when {
        days > 0 -> "${days}d ${hours}h"
        hours > 0 -> "${hours}h ${minutes}m"
        else -> "${minutes}m"
    }
}

fun formatPercent(value: Double): String = "${value.roundToInt()}%"

fun formatTemp(tempC: Double?, available: Boolean = true): String =
    if (available && tempC != null) "${tempC.roundToInt()}°C" else NO_VALUE

/** A heartbeat that never happened (`lastEpochSecs <= 0`) is stale too. */
fun isHeartbeatStale(
    lastEpochSecs: Long,
    nowEpochSecs: Long,
    thresholdSecs: Long = HEARTBEAT_STALE_SECS,
): Boolean = lastEpochSecs <= 0 || nowEpochSecs - lastEpochSecs > thresholdSecs

/**
 * Watch face short text (7 characters at most), e.g. `OK 48°` or `!2 78°`.
 * Falls back to the CPU load when there is no temperature sensor.
 */
fun complicationShortText(payload: WearSnapshotPayload?): String {
    if (payload == null) return "--"
    val prefix = when {
        payload.overallSeverity == Severity.OK -> "OK"
        payload.activeAlerts.isEmpty() -> "!"
        else -> "!${payload.activeAlerts.size.coerceAtMost(9)}"
    }
    val temperature = payload.tempC.takeIf { payload.tempAvailable }
    val reading = if (temperature != null) {
        "${temperature.roundToInt()}°"
    } else {
        formatPercent(payload.cpuPct.coerceIn(0.0, 100.0))
    }
    return "$prefix $reading".take(7)
}

/** CPU load clamped to `0..100` for ranged value complications. */
fun complicationRangedValue(payload: WearSnapshotPayload?): Float =
    payload?.cpuPct?.toFloat()?.coerceIn(0f, 100f) ?: 0f
