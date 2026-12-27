package com.giuliano.homepulse.mobile.ui.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Watch
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.giuliano.homepulse.mobile.R
import com.giuliano.homepulse.mobile.ui.UiState
import com.giuliano.homepulse.mobile.ui.theme.HpColors
import com.giuliano.homepulse.mobile.ui.theme.color
import com.giuliano.homepulse.mobile.ui.theme.labelRes
import com.giuliano.homepulse.shared.HISTORY_WINDOWS
import com.giuliano.homepulse.shared.HistoryPoint
import com.giuliano.homepulse.shared.SnapshotResponse
import com.giuliano.homepulse.shared.formatBitsPerSec
import com.giuliano.homepulse.shared.formatPercent
import com.giuliano.homepulse.shared.formatTemp
import com.giuliano.homepulse.shared.formatUptime

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DashboardScreen(
    state: UiState,
    onRefresh: () -> Unit,
    onSelectWindow: (String) -> Unit,
) {
    PullToRefreshBox(
        isRefreshing = state.isRefreshing,
        onRefresh = onRefresh,
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item { Header(state, onRefresh) }
            state.error?.let { error ->
                item { Text(error, color = MaterialTheme.colorScheme.error) }
            }
            val snapshot = state.snapshot
            if (snapshot == null) {
                item {
                    Text(
                        stringResource(
                            if (state.serverUrl.isBlank()) {
                                R.string.dashboard_not_configured
                            } else {
                                R.string.dashboard_no_data
                            },
                        ),
                    )
                }
            } else {
                item { HealthBanner(snapshot, state.fetchedAtEpoch) }
                item { MetricCards(snapshot) }
                item { HistoryCard(state.historyWindow, state.history, onSelectWindow) }
                item { ContainersCard(snapshot) }
                item { ProbesCard(snapshot) }
            }
        }
    }
}

@Composable
private fun Header(state: UiState, onRefresh: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(stringResource(R.string.app_name), style = MaterialTheme.typography.headlineSmall)
            val connected = !state.watches.isNullOrEmpty()
            val tint = if (connected) HpColors.Emerald else HpColors.Muted
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(
                    Icons.Filled.Watch,
                    contentDescription = null,
                    tint = tint,
                    modifier = Modifier.padding(end = 4.dp),
                )
                Text(
                    text = when {
                        state.watches == null -> stringResource(R.string.watch_unavailable)
                        connected -> stringResource(
                            R.string.watch_connected,
                            state.watches.joinToString(),
                        )
                        else -> stringResource(R.string.watch_disconnected)
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = tint,
                )
            }
        }
        IconButton(onClick = onRefresh, enabled = !state.isRefreshing) {
            Icon(Icons.Filled.Refresh, contentDescription = stringResource(R.string.action_refresh))
        }
    }
}

@Composable
private fun HealthBanner(snapshot: SnapshotResponse, fetchedAtEpoch: Long) {
    val severity = snapshot.overallSeverity
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = severity.color().copy(alpha = 0.18f)),
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(
                stringResource(severity.labelRes()),
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.Bold,
                color = severity.color(),
            )
            Text(
                stringResource(
                    R.string.dashboard_host_uptime,
                    snapshot.hostName,
                    formatUptime(snapshot.host.uptimeSecs),
                ),
            )
            Text(
                stringResource(R.string.dashboard_updated, formatEpoch(fetchedAtEpoch)),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (snapshot.mockMode) {
                Text(
                    stringResource(R.string.dashboard_mock_mode),
                    style = MaterialTheme.typography.labelMedium,
                    color = HpColors.Amber,
                )
            }
        }
    }
}

@Composable
private fun MetricCards(snapshot: SnapshotResponse) {
    val host = snapshot.host
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            MetricCard(
                stringResource(R.string.metric_cpu),
                formatPercent(host.cpuPct),
                stringResource(R.string.metric_load, host.load1m, host.load5m, host.load15m),
                Modifier.weight(1f),
            )
            MetricCard(
                stringResource(R.string.metric_ram),
                formatPercent(host.ramPct),
                stringResource(
                    R.string.metric_ram_detail,
                    host.ramUsedMb / 1024,
                    host.ramTotalMb / 1024,
                ),
                Modifier.weight(1f),
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            MetricCard(
                stringResource(R.string.metric_temp),
                formatTemp(snapshot.thermal.maxTempC, snapshot.thermal.available),
                stringResource(R.string.metric_swap, formatPercent(host.swapPct)),
                Modifier.weight(1f),
            )
            val smart = when {
                !snapshot.storage.smartAvailable -> R.string.smart_unavailable
                snapshot.storage.smartHealthy == false -> R.string.smart_failing
                else -> R.string.smart_healthy
            }
            MetricCard(
                stringResource(R.string.metric_disk),
                formatPercent(snapshot.storage.maxDiskPct),
                stringResource(smart),
                Modifier.weight(1f),
            )
        }
        Text(
            stringResource(
                R.string.metric_network,
                formatBitsPerSec(host.netRxBps),
                formatBitsPerSec(host.netTxBps),
            ),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun MetricCard(title: String, value: String, detail: String, modifier: Modifier) {
    SectionCard(title, modifier) {
        Text(value, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.Bold)
        Text(
            detail,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun HistoryCard(window: String, points: List<HistoryPoint>, onSelectWindow: (String) -> Unit) {
    SectionCard(stringResource(R.string.history_title)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            HISTORY_WINDOWS.forEach { option ->
                FilterChip(
                    selected = option == window,
                    onClick = { onSelectWindow(option) },
                    label = { Text(option) },
                )
            }
        }
        if (points.size < 2) {
            Text(
                stringResource(R.string.history_empty),
                style = MaterialTheme.typography.bodySmall,
            )
        } else {
            val description = stringResource(
                R.string.history_description,
                window,
                formatPercent(points.last().cpuPct),
                formatPercent(points.last().ramPct),
            )
            Canvas(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(96.dp)
                    .semantics { contentDescription = description },
            ) {
                sparkline(points.map { it.cpuPct }, HpColors.Emerald)
                sparkline(points.map { it.ramPct }, HpColors.Amber)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Text(stringResource(R.string.metric_cpu), color = HpColors.Emerald)
                Text(stringResource(R.string.metric_ram), color = HpColors.Amber)
            }
        }
    }
}

/** Draws percentages (0..100) across the whole canvas. */
private fun DrawScope.sparkline(values: List<Double>, color: Color) {
    val stepX = size.width / (values.size - 1)
    val path = Path()
    values.forEachIndexed { index, value ->
        val point = Offset(
            x = index * stepX,
            y = size.height * (1f - (value.toFloat() / 100f).coerceIn(0f, 1f)),
        )
        if (index == 0) path.moveTo(point.x, point.y) else path.lineTo(point.x, point.y)
    }
    drawPath(path, color, style = Stroke(width = 2.dp.toPx(), cap = StrokeCap.Round))
}

@Composable
private fun ContainersCard(snapshot: SnapshotResponse) {
    val docker = snapshot.docker
    SectionCard(stringResource(R.string.containers_title)) {
        if (!docker.available) {
            Text(stringResource(R.string.containers_unavailable))
            return@SectionCard
        }
        Text(stringResource(R.string.containers_summary, docker.running, docker.stopped))
        docker.containers.forEach { container ->
            Row(modifier = Modifier.fillMaxWidth()) {
                Text(container.name, modifier = Modifier.weight(1f))
                Text(
                    container.status.ifBlank { container.state },
                    color = if (container.state == "running") HpColors.Emerald else HpColors.Red,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}

@Composable
private fun ProbesCard(snapshot: SnapshotResponse) {
    val probes = snapshot.probes
    SectionCard(stringResource(R.string.probes_title)) {
        Text(
            stringResource(
                if (probes.tailscaleOnline) R.string.tailscale_online else R.string.tailscale_offline,
            ),
            color = if (probes.tailscaleOnline) HpColors.Emerald else HpColors.Red,
        )
        probes.checks.forEach { check ->
            Row(modifier = Modifier.fillMaxWidth()) {
                Text(check.name, modifier = Modifier.weight(1f))
                val latency = check.latencyMs
                Text(
                    when {
                        !check.ok -> stringResource(R.string.probe_failed)
                        latency != null -> stringResource(R.string.probe_latency, latency)
                        else -> stringResource(R.string.probe_ok)
                    },
                    color = if (check.ok) HpColors.Emerald else HpColors.Red,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}
