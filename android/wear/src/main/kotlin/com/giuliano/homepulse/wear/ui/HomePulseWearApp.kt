package com.giuliano.homepulse.wear.ui

import android.content.Context
import android.os.VibrationEffect
import android.os.Vibrator
import android.widget.Toast
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.wear.compose.navigation.SwipeDismissableNavHost
import androidx.wear.compose.navigation.composable
import androidx.wear.compose.navigation.rememberSwipeDismissableNavController
import com.giuliano.homepulse.wear.ui.screens.ActionsScreen
import com.giuliano.homepulse.wear.ui.screens.AlertsScreen
import com.giuliano.homepulse.wear.ui.screens.SummaryScreen

private const val ROUTE_SUMMARY = "summary"
private const val ROUTE_ALERTS = "alerts"
private const val ROUTE_ACTIONS = "actions"

@Composable
fun HomePulseWearApp(viewModel: WearViewModel = viewModel()) {
    val payload by viewModel.payload.collectAsStateWithLifecycle()
    val pendingActionId by viewModel.pendingActionId.collectAsStateWithLifecycle()
    val navController = rememberSwipeDismissableNavController()
    val context = LocalContext.current
    val haptics = LocalHapticFeedback.current

    LaunchedEffect(viewModel) {
        viewModel.feedback.collect { feedback ->
            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
            vibrate(context, feedback.ok)
            Toast.makeText(context, feedback.message, Toast.LENGTH_SHORT).show()
        }
    }

    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        viewModel.sync(announce = false)
    }

    SwipeDismissableNavHost(navController = navController, startDestination = ROUTE_SUMMARY) {
        composable(ROUTE_SUMMARY) {
            SummaryScreen(
                payload = payload,
                onOpenAlerts = { navController.navigate(ROUTE_ALERTS) },
                onOpenActions = { navController.navigate(ROUTE_ACTIONS) },
                onSync = { viewModel.sync(announce = true) },
            )
        }
        composable(ROUTE_ALERTS) {
            AlertsScreen(payload = payload, onSnooze = viewModel::snooze)
        }
        composable(ROUTE_ACTIONS) {
            ActionsScreen(
                payload = payload,
                pendingActionId = pendingActionId,
                onRunAction = viewModel::runAction,
            )
        }
    }
}

/** One pulse on success, two on failure. */
private fun vibrate(context: Context, ok: Boolean) {
    val vibrator = context.getSystemService(Vibrator::class.java) ?: return
    val effect = if (ok) {
        VibrationEffect.createOneShot(80, VibrationEffect.DEFAULT_AMPLITUDE)
    } else {
        VibrationEffect.createWaveform(longArrayOf(0, 120, 100, 120), -1)
    }
    vibrator.vibrate(effect)
}
