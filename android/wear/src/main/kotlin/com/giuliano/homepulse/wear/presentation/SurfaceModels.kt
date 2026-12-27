package com.giuliano.homepulse.wear.presentation

import com.giuliano.homepulse.shared.Severity
import com.giuliano.homepulse.shared.WearSnapshotPayload
import com.giuliano.homepulse.shared.complicationRangedValue
import com.giuliano.homepulse.shared.complicationShortText
import com.giuliano.homepulse.shared.formatPercent
import com.giuliano.homepulse.shared.formatTemp
import com.giuliano.homepulse.shared.isHeartbeatStale

/** The phone syncs every 15 minutes, so data is old after a little more than two periods. */
const val WEAR_STALE_SECS: Long = 35L * 60

/** What the tile shows, independent from ProtoLayout. */
data class TileModel(
    val severity: Severity,
    val hostName: String,
    val cpu: String,
    val ram: String,
    val temp: String,
    val alertCount: Int,
    val stale: Boolean,
)

/** What the complications show, independent from the watch face API. */
data class ComplicationModel(
    val shortText: String,
    val cpuValue: Float,
    val cpuText: String,
)

/** Null when nothing was received from the phone yet. */
fun tileModel(payload: WearSnapshotPayload?, nowEpochSecs: Long): TileModel? =
    payload?.let {
        TileModel(
            severity = it.overallSeverity,
            hostName = it.hostName,
            cpu = formatPercent(it.cpuPct),
            ram = formatPercent(it.ramPct),
            temp = formatTemp(it.tempC, it.tempAvailable),
            alertCount = it.activeAlerts.size,
            stale = isHeartbeatStale(it.updatedAtEpoch, nowEpochSecs, WEAR_STALE_SECS),
        )
    }

fun complicationModel(payload: WearSnapshotPayload?): ComplicationModel {
    val cpu = complicationRangedValue(payload)
    return ComplicationModel(
        shortText = complicationShortText(payload),
        cpuValue = cpu,
        cpuText = if (payload == null) "--" else formatPercent(cpu.toDouble()),
    )
}
