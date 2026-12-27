package com.giuliano.homepulse.wear.ui.screens

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.wear.compose.foundation.lazy.items
import androidx.wear.compose.material.ListHeader
import androidx.wear.compose.material.MaterialTheme
import androidx.wear.compose.material.Text
import com.giuliano.homepulse.shared.QuickAction
import com.giuliano.homepulse.shared.WearSnapshotPayload
import com.giuliano.homepulse.wear.R
import com.giuliano.homepulse.wear.ui.theme.WearPalette

@Composable
fun ActionsScreen(
    payload: WearSnapshotPayload?,
    pendingActionId: String?,
    onRunAction: (QuickAction) -> Unit,
) {
    val actions = payload?.quickActions.orEmpty()
    WearScreen {
        item { ListHeader { Text(stringResource(R.string.actions_title)) } }
        if (actions.isEmpty()) {
            item { Text(stringResource(R.string.actions_none), textAlign = TextAlign.Center) }
        } else {
            item {
                Text(
                    stringResource(R.string.actions_hint),
                    style = MaterialTheme.typography.caption3,
                    color = WearPalette.Muted,
                )
            }
        }
        items(actions) { action ->
            HoldToConfirmButton(
                key = action.id,
                label = action.label.ifBlank { action.id },
                sublabel = if (pendingActionId == action.id) {
                    stringResource(R.string.actions_sending)
                } else {
                    action.target
                },
                enabled = pendingActionId == null,
                onConfirmed = { onRunAction(action) },
            )
        }
    }
}
