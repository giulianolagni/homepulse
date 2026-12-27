package com.giuliano.homepulse.wear.ui.screens

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.wear.compose.material.MaterialTheme
import androidx.wear.compose.material.Text
import com.giuliano.homepulse.wear.R
import com.giuliano.homepulse.wear.ui.theme.WearPalette
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

private const val HOLD_MS = 1500

/**
 * Runs [onConfirmed] only after the button is held for 1.5 seconds, filling a progress bar
 * meanwhile. Releasing early or scrolling cancels.
 */
@Composable
fun HoldToConfirmButton(
    key: String,
    label: String,
    sublabel: String,
    enabled: Boolean,
    onConfirmed: () -> Unit,
) {
    val progress = remember(key) { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    val confirm by rememberUpdatedState(onConfirmed)
    val holdDescription = stringResource(R.string.actions_hold)

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .alpha(if (enabled) 1f else 0.5f)
            .clip(RoundedCornerShape(26.dp))
            .background(WearPalette.Surface)
            .drawBehind {
                drawRect(
                    color = WearPalette.Emerald.copy(alpha = 0.55f),
                    size = Size(size.width * progress.value, size.height),
                )
            }
            .semantics(mergeDescendants = true) {
                role = Role.Button
                // Screen reader users confirm with their own long press gesture.
                if (enabled) {
                    onLongClick(label = holdDescription) {
                        confirm()
                        true
                    }
                }
            }
            .pointerInput(key, enabled) {
                if (!enabled) return@pointerInput
                detectTapGestures(
                    onPress = {
                        val animation = scope.launch {
                            progress.snapTo(0f)
                            progress.animateTo(1f, tween(HOLD_MS, easing = LinearEasing))
                        }
                        // Null means the finger was still down when the time was up.
                        val released = withTimeoutOrNull(HOLD_MS.toLong()) { tryAwaitRelease() }
                        animation.cancel()
                        if (released == null) {
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            confirm()
                        }
                        scope.launch { progress.snapTo(0f) }
                    },
                )
            }
            .padding(horizontal = 14.dp, vertical = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(label, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
            Text(sublabel, style = MaterialTheme.typography.caption3, color = WearPalette.Muted)
        }
    }
}
