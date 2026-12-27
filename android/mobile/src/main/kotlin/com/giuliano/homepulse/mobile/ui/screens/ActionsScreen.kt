package com.giuliano.homepulse.mobile.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.giuliano.homepulse.mobile.R
import com.giuliano.homepulse.mobile.ui.ActionFeedback
import com.giuliano.homepulse.mobile.ui.UiState
import com.giuliano.homepulse.mobile.ui.theme.HpColors
import com.giuliano.homepulse.shared.QuickAction

@Composable
fun ActionsScreen(state: UiState, onRunAction: (QuickAction) -> Unit) {
    var pending by remember { mutableStateOf<QuickAction?>(null) }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item { Text(stringResource(R.string.actions_title), style = MaterialTheme.typography.titleLarge) }
        state.error?.let { error ->
            item { Text(error, color = MaterialTheme.colorScheme.error) }
        }
        state.actionFeedback?.let { feedback ->
            item { FeedbackCard(feedback) }
        }
        if (state.actions.isEmpty()) {
            item { Text(stringResource(R.string.actions_none)) }
        }
        items(state.actions, key = { it.id }) { action ->
            SectionCard(action.label.ifBlank { action.id }) {
                Text(
                    stringResource(R.string.actions_target, action.target, action.cooldownSecs),
                    style = MaterialTheme.typography.bodySmall,
                )
                if (state.runningActionId == action.id) {
                    LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                }
                Button(
                    onClick = { pending = action },
                    enabled = state.runningActionId == null,
                ) {
                    Text(stringResource(R.string.actions_run))
                }
            }
        }
    }

    pending?.let { action ->
        AlertDialog(
            onDismissRequest = { pending = null },
            title = { Text(stringResource(R.string.actions_confirm_title)) },
            text = {
                Text(
                    stringResource(
                        R.string.actions_confirm_text,
                        action.label.ifBlank { action.id },
                        action.target,
                    ),
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        pending = null
                        onRunAction(action)
                    },
                ) { Text(stringResource(R.string.actions_confirm)) }
            },
            dismissButton = {
                TextButton(onClick = { pending = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            },
        )
    }
}

@Composable
private fun FeedbackCard(feedback: ActionFeedback) {
    SectionCard(feedback.label) {
        Text(
            stringResource(if (feedback.ok) R.string.actions_success else R.string.actions_failure),
            color = if (feedback.ok) HpColors.Emerald else HpColors.Red,
        )
        Text(feedback.message)
    }
}
