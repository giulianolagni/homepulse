package com.giuliano.homepulse.shared

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** Paths and keys of the phone <-> watch Wearable Data Layer protocol. */
object WearContract {
    const val PATH_SNAPSHOT = "/homepulse/snapshot"
    const val PATH_REQUEST_SYNC = "/homepulse/request_sync"
    const val PATH_ACTION_REQUEST = "/homepulse/action_request"
    const val PATH_ACTION_RESULT = "/homepulse/action_result"
    const val PATH_SNOOZE_ALERT = "/homepulse/snooze_alert"

    /** DataItem key holding the JSON encoded [WearSnapshotPayload]. */
    const val KEY_PAYLOAD = "payload"

    /** DataItem key that makes every publication distinct, so it is always delivered. */
    const val KEY_SENT_AT = "sent_at"

    /** Prefix of the [WearActionResult.nonce] used to answer a snooze request. */
    const val SNOOZE_NONCE_PREFIX = "snooze:"

    const val MAX_WEAR_ALERTS = 10
    const val MAX_WEAR_MESSAGE_LENGTH = 140
}

/** Compact snapshot mirrored to the watch. It must never carry URLs or tokens. */
@Serializable
data class WearSnapshotPayload(
    @SerialName("overall_severity") val overallSeverity: Severity = Severity.OK,
    @SerialName("host_name") val hostName: String = "",
    @SerialName("cpu_pct") val cpuPct: Double = 0.0,
    @SerialName("ram_pct") val ramPct: Double = 0.0,
    @SerialName("temp_c") val tempC: Double? = null,
    @SerialName("temp_available") val tempAvailable: Boolean = false,
    @SerialName("disk_pct") val diskPct: Double = 0.0,
    @SerialName("containers_up") val containersUp: Int = 0,
    @SerialName("containers_down") val containersDown: Int = 0,
    @SerialName("tailscale_online") val tailscaleOnline: Boolean = false,
    @SerialName("active_alerts") val activeAlerts: List<WearAlertSummary> = emptyList(),
    @SerialName("quick_actions") val quickActions: List<QuickAction> = emptyList(),
    @SerialName("updated_at_epoch") val updatedAtEpoch: Long = 0,
)

@Serializable
data class WearAlertSummary(
    val id: String,
    val severity: Severity = Severity.WARNING,
    val title: String = "",
    val message: String = "",
    @SerialName("snoozed_until_epoch") val snoozedUntilEpoch: Long? = null,
)

@Serializable
data class WearActionRequest(
    val actionId: String,
    val target: String,
    val nonce: String,
)

@Serializable
data class WearActionResult(
    val nonce: String,
    val ok: Boolean,
    val message: String = "",
)

@Serializable
data class WearSnoozeRequest(
    val alertId: String,
    val duration: String,
)

fun SnapshotResponse.toWearPayload(): WearSnapshotPayload {
    val temperature = thermal.maxTempC.takeIf { thermal.available }
    return WearSnapshotPayload(
        overallSeverity = overallSeverity,
        hostName = hostName,
        cpuPct = host.cpuPct,
        ramPct = host.ramPct,
        tempC = temperature,
        tempAvailable = temperature != null,
        diskPct = storage.maxDiskPct,
        containersUp = docker.running,
        containersDown = docker.stopped,
        tailscaleOnline = probes.tailscaleOnline,
        activeAlerts = activeAlerts
            .filter { it.resolvedAtEpoch == null }
            .sortedByDescending { it.severity }
            .take(WearContract.MAX_WEAR_ALERTS)
            .map { alert ->
                WearAlertSummary(
                    id = alert.id,
                    severity = alert.severity,
                    title = alert.title,
                    message = alert.message.take(WearContract.MAX_WEAR_MESSAGE_LENGTH),
                    snoozedUntilEpoch = alert.snoozedUntilEpoch,
                )
            },
        quickActions = quickActions,
        updatedAtEpoch = updatedAtEpoch,
    )
}
