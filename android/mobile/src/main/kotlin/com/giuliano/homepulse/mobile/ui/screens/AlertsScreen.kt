package com.giuliano.homepulse.mobile.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.giuliano.homepulse.mobile.R
import com.giuliano.homepulse.mobile.ui.UiState
import com.giuliano.homepulse.shared.AlertItem
import com.giuliano.homepulse.shared.SNOOZE_DURATIONS
import com.giuliano.homepulse.shared.isSnoozed

@Composable
fun AlertsScreen(state: UiState, onSnooze: (String, String) -> Unit) {
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        state.error?.let { error ->
            item { Text(error, color = MaterialTheme.colorScheme.error) }
        }
        item { Text(stringResource(R.string.alerts_active), style = MaterialTheme.typography.titleLarge) }
        if (state.activeAlerts.isEmpty()) {
            item { Text(stringResource(R.string.alerts_none_active)) }
        }
        items(state.activeAlerts) { alert ->
            AlertCard(alert, onSnooze = { duration -> onSnooze(alert.id, duration) })
        }
        item { Text(stringResource(R.string.alerts_recent), style = MaterialTheme.typography.titleLarge) }
        if (state.recentAlerts.isEmpty()) {
            item { Text(stringResource(R.string.alerts_none_recent)) }
        }
        items(state.recentAlerts) { alert ->
            AlertCard(alert, onSnooze = null)
        }
    }
}

@Composable
private fun AlertCard(alert: AlertItem, onSnooze: ((String) -> Unit)?) {
    SectionCard(alert.title.ifBlank { alert.ruleId }) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SeverityBadge(alert.severity)
            Text(
                formatEpoch(alert.startedAtEpoch),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Text(alert.message)
        alert.resolvedAtEpoch?.let {
            Text(
                stringResource(R.string.alert_resolved_at, formatEpoch(it)),
                style = MaterialTheme.typography.bodySmall,
            )
        }
        if (onSnooze != null) {
            if (alert.isSnoozed(System.currentTimeMillis() / 1000)) {
                Text(
                    stringResource(
                        R.string.alert_snoozed_until,
                        formatEpoch(alert.snoozedUntilEpoch ?: 0),
                    ),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                SNOOZE_DURATIONS.forEach { duration ->
                    OutlinedButton(onClick = { onSnooze(duration) }) { Text(duration) }
                }
            }
        }
    }
}
