package com.giuliano.homepulse.wear.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.wear.compose.material.Chip
import androidx.wear.compose.material.ChipDefaults
import androidx.wear.compose.material.ListHeader
import androidx.wear.compose.material.MaterialTheme
import androidx.wear.compose.material.Text
import com.giuliano.homepulse.shared.WearSnapshotPayload
import com.giuliano.homepulse.shared.formatPercent
import com.giuliano.homepulse.shared.formatTemp
import com.giuliano.homepulse.shared.isHeartbeatStale
import com.giuliano.homepulse.wear.R
import com.giuliano.homepulse.wear.presentation.WEAR_STALE_SECS
import com.giuliano.homepulse.wear.ui.theme.WearPalette
import com.giuliano.homepulse.wear.ui.theme.color
import com.giuliano.homepulse.wear.ui.theme.labelRes

@Composable
fun SummaryScreen(
    payload: WearSnapshotPayload?,
    onOpenAlerts: () -> Unit,
    onOpenActions: () -> Unit,
    onSync: () -> Unit,
) {
    WearScreen {
        item {
            ListHeader {
                Text(payload?.hostName?.ifBlank { null } ?: stringResource(R.string.app_name))
            }
        }
        if (payload == null) {
            item { Text(stringResource(R.string.no_data), textAlign = TextAlign.Center) }
        } else {
            item { SeverityPill(payload) }
            item {
                MetricRow(
                    stringResource(R.string.metric_cpu) to formatPercent(payload.cpuPct),
                    stringResource(R.string.metric_ram) to formatPercent(payload.ramPct),
                )
            }
            item {
                MetricRow(
                    stringResource(R.string.metric_temp) to
                        formatTemp(payload.tempC, payload.tempAvailable),
                    stringResource(R.string.metric_disk) to formatPercent(payload.diskPct),
                )
            }
            item {
                Text(
                    stringResource(
                        R.string.containers_summary,
                        payload.containersUp,
                        payload.containersDown,
                    ),
                    style = MaterialTheme.typography.caption2,
                )
            }
            item {
                Text(
                    stringResource(
                        if (payload.tailscaleOnline) {
                            R.string.tailscale_online
                        } else {
                            R.string.tailscale_offline
                        },
                    ),
                    style = MaterialTheme.typography.caption2,
                    color = if (payload.tailscaleOnline) WearPalette.Emerald else WearPalette.Red,
                )
            }
            item {
                Chip(
                    onClick = onOpenAlerts,
                    label = {
                        Text(stringResource(R.string.alerts_count, payload.activeAlerts.size))
                    },
                    colors = if (payload.activeAlerts.isEmpty()) {
                        ChipDefaults.secondaryChipColors()
                    } else {
                        ChipDefaults.primaryChipColors(
                            backgroundColor = payload.overallSeverity.color(),
                            contentColor = WearPalette.Black,
                        )
                    },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            item {
                Chip(
                    onClick = onOpenActions,
                    label = { Text(stringResource(R.string.actions_title)) },
                    colors = ChipDefaults.secondaryChipColors(),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        item {
            Chip(
                onClick = onSync,
                label = { Text(stringResource(R.string.sync)) },
                colors = ChipDefaults.secondaryChipColors(),
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

@Composable
private fun SeverityPill(payload: WearSnapshotPayload) {
    val color = payload.overallSeverity.color()
    val stale = isHeartbeatStale(
        payload.updatedAtEpoch,
        System.currentTimeMillis() / 1000,
        WEAR_STALE_SECS,
    )
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            stringResource(payload.overallSeverity.labelRes()),
            color = WearPalette.Black,
            fontWeight = FontWeight.Bold,
            modifier = Modifier
                .background(color, RoundedCornerShape(50))
                .padding(horizontal = 16.dp, vertical = 4.dp),
        )
        if (stale) {
            Text(
                stringResource(R.string.stale_data),
                color = WearPalette.Amber,
                style = MaterialTheme.typography.caption3,
            )
        }
    }
}

@Composable
private fun MetricRow(first: Pair<String, String>, second: Pair<String, String>) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceEvenly,
    ) {
        listOf(first, second).forEach { (label, value) ->
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(label, style = MaterialTheme.typography.caption3, color = WearPalette.Muted)
                Text(value, style = MaterialTheme.typography.title2)
            }
        }
    }
}
