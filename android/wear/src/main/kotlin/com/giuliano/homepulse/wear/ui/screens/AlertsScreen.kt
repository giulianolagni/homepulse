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
import androidx.wear.compose.foundation.lazy.items
import androidx.wear.compose.material.ChipDefaults
import androidx.wear.compose.material.CompactChip
import androidx.wear.compose.material.ListHeader
import androidx.wear.compose.material.MaterialTheme
import androidx.wear.compose.material.Text
import com.giuliano.homepulse.shared.WearAlertSummary
import com.giuliano.homepulse.shared.WearSnapshotPayload
import com.giuliano.homepulse.wear.R
import com.giuliano.homepulse.wear.ui.theme.WearPalette
import com.giuliano.homepulse.wear.ui.theme.color

/** The watch offers the short snooze durations only. */
private val WEAR_SNOOZE_DURATIONS = listOf("15m", "1h")

@Composable
fun AlertsScreen(payload: WearSnapshotPayload?, onSnooze: (String, String) -> Unit) {
    val alerts = payload?.activeAlerts.orEmpty()
    WearScreen {
        item { ListHeader { Text(stringResource(R.string.alerts_title)) } }
        if (alerts.isEmpty()) {
            item { Text(stringResource(R.string.alerts_none), textAlign = TextAlign.Center) }
        }
        items(alerts) { alert ->
            AlertCard(alert, onSnooze = { duration -> onSnooze(alert.id, duration) })
        }
    }
}

@Composable
private fun AlertCard(alert: WearAlertSummary, onSnooze: (String) -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(WearPalette.Surface, RoundedCornerShape(20.dp))
            .padding(10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            alert.title,
            color = alert.severity.color(),
            fontWeight = FontWeight.Bold,
            textAlign = TextAlign.Center,
        )
        Text(
            alert.message,
            style = MaterialTheme.typography.caption2,
            textAlign = TextAlign.Center,
        )
        if ((alert.snoozedUntilEpoch ?: 0L) > System.currentTimeMillis() / 1000) {
            Text(
                stringResource(R.string.alert_snoozed),
                style = MaterialTheme.typography.caption3,
                color = WearPalette.Muted,
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            WEAR_SNOOZE_DURATIONS.forEach { duration ->
                CompactChip(
                    onClick = { onSnooze(duration) },
                    label = { Text(duration) },
                    colors = ChipDefaults.secondaryChipColors(),
                )
            }
        }
    }
}
