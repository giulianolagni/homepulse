package com.giuliano.homepulse.shared

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/**
 * JSON configuration used for the HomePulse API v1 and the Wearable Data Layer.
 *
 * Unknown keys are ignored so that newer agents keep working with older apps.
 */
val HomePulseJson: Json = Json {
    ignoreUnknownKeys = true
    encodeDefaults = true
    coerceInputValues = true
}

/** Declared from least to most severe, so the natural enum order is the severity order. */
@Serializable
enum class Severity {
    @SerialName("ok")
    OK,

    @SerialName("warning")
    WARNING,

    @SerialName("critical")
    CRITICAL,
}

@Serializable
data class HealthResponse(
    val status: String,
    val version: String = "",
    @SerialName("mock_mode") val mockMode: Boolean = false,
    @SerialName("uptime_secs") val uptimeSecs: Long = 0,
)

@Serializable
data class SnapshotResponse(
    @SerialName("schema_version") val schemaVersion: Int = 1,
    @SerialName("host_name") val hostName: String,
    @SerialName("mock_mode") val mockMode: Boolean = false,
    @SerialName("overall_severity") val overallSeverity: Severity = Severity.OK,
    @SerialName("updated_at_epoch") val updatedAtEpoch: Long,
    val host: HostMetrics = HostMetrics(),
    val thermal: ThermalMetrics = ThermalMetrics(),
    val storage: StorageMetrics = StorageMetrics(),
    val docker: DockerMetrics = DockerMetrics(),
    val probes: ProbesMetrics = ProbesMetrics(),
    @SerialName("active_alerts") val activeAlerts: List<AlertItem> = emptyList(),
    @SerialName("quick_actions") val quickActions: List<QuickAction> = emptyList(),
)

@Serializable
data class HostMetrics(
    @SerialName("cpu_pct") val cpuPct: Double = 0.0,
    @SerialName("load_1m") val load1m: Double = 0.0,
    @SerialName("load_5m") val load5m: Double = 0.0,
    @SerialName("load_15m") val load15m: Double = 0.0,
    @SerialName("ram_pct") val ramPct: Double = 0.0,
    @SerialName("ram_used_mb") val ramUsedMb: Double = 0.0,
    @SerialName("ram_total_mb") val ramTotalMb: Double = 0.0,
    @SerialName("swap_pct") val swapPct: Double = 0.0,
    @SerialName("uptime_secs") val uptimeSecs: Long = 0,
    @SerialName("net_rx_bps") val netRxBps: Double = 0.0,
    @SerialName("net_tx_bps") val netTxBps: Double = 0.0,
)

@Serializable
data class ThermalMetrics(
    val available: Boolean = false,
    @SerialName("max_temp_c") val maxTempC: Double? = null,
    val sensors: List<ThermalSensor> = emptyList(),
)

@Serializable
data class ThermalSensor(
    val label: String,
    @SerialName("temp_c") val tempC: Double,
)

@Serializable
data class StorageMetrics(
    @SerialName("max_disk_pct") val maxDiskPct: Double = 0.0,
    val partitions: List<PartitionInfo> = emptyList(),
    @SerialName("smart_healthy") val smartHealthy: Boolean? = null,
    @SerialName("smart_available") val smartAvailable: Boolean = false,
    @SerialName("smart_reallocated_sectors") val smartReallocatedSectors: Long? = null,
)

@Serializable
data class PartitionInfo(
    val mount: String,
    @SerialName("used_pct") val usedPct: Double = 0.0,
    @SerialName("used_gb") val usedGb: Double = 0.0,
    @SerialName("total_gb") val totalGb: Double = 0.0,
)

@Serializable
data class DockerMetrics(
    val available: Boolean = false,
    val running: Int = 0,
    val stopped: Int = 0,
    val containers: List<ContainerInfo> = emptyList(),
)

@Serializable
data class ContainerInfo(
    val name: String,
    val state: String = "",
    val status: String = "",
    @SerialName("protected") val isProtected: Boolean = false,
)

@Serializable
data class ProbesMetrics(
    @SerialName("tailscale_online") val tailscaleOnline: Boolean = false,
    val checks: List<ProbeCheck> = emptyList(),
)

@Serializable
data class ProbeCheck(
    val name: String,
    val kind: String = "",
    val ok: Boolean = false,
    @SerialName("latency_ms") val latencyMs: Double? = null,
    val detail: String? = null,
)

@Serializable
data class AlertItem(
    val id: String,
    @SerialName("rule_id") val ruleId: String = "",
    val severity: Severity = Severity.WARNING,
    val state: String = "",
    val title: String = "",
    val message: String = "",
    val value: Double? = null,
    @SerialName("started_at_epoch") val startedAtEpoch: Long = 0,
    @SerialName("snoozed_until_epoch") val snoozedUntilEpoch: Long? = null,
    @SerialName("resolved_at_epoch") val resolvedAtEpoch: Long? = null,
)

@Serializable
data class QuickAction(
    val id: String,
    val kind: String = "",
    val label: String = "",
    val target: String = "",
    @SerialName("cooldown_secs") val cooldownSecs: Long = 0,
)

@Serializable
data class HistoryResponse(
    val window: String,
    val points: List<HistoryPoint> = emptyList(),
)

@Serializable
data class HistoryPoint(
    @SerialName("ts_epoch") val tsEpoch: Long,
    @SerialName("cpu_pct") val cpuPct: Double = 0.0,
    @SerialName("ram_pct") val ramPct: Double = 0.0,
    @SerialName("temp_max_c") val tempMaxC: Double? = null,
    @SerialName("disk_max_pct") val diskMaxPct: Double = 0.0,
    @SerialName("net_rx_bps") val netRxBps: Double = 0.0,
    @SerialName("net_tx_bps") val netTxBps: Double = 0.0,
    @SerialName("containers_up") val containersUp: Int = 0,
    @SerialName("containers_down") val containersDown: Int = 0,
)

@Serializable
data class AlertsResponse(
    val active: List<AlertItem> = emptyList(),
    val recent: List<AlertItem> = emptyList(),
)

@Serializable
data class SnoozeRequest(
    val duration: String,
)

@Serializable
data class SnoozeResponse(
    val ok: Boolean,
    @SerialName("alert_id") val alertId: String,
    @SerialName("snoozed_until_epoch") val snoozedUntilEpoch: Long,
)

@Serializable
data class ActionsResponse(
    val actions: List<QuickAction> = emptyList(),
)

@Serializable
data class ActionRequest(
    val source: String = "mobile",
)

@Serializable
data class ActionResponse(
    val ok: Boolean,
    @SerialName("action_id") val actionId: String,
    val nonce: String = "",
    val status: String = "",
    val message: String = "",
    @SerialName("duration_ms") val durationMs: Long = 0,
)
