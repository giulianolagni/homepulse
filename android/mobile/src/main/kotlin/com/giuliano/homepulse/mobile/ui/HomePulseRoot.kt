package com.giuliano.homepulse.mobile.ui

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Bolt
import androidx.compose.material.icons.filled.Dashboard
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import com.giuliano.homepulse.mobile.R
import com.giuliano.homepulse.mobile.ui.screens.ActionsScreen
import com.giuliano.homepulse.mobile.ui.screens.AlertsScreen
import com.giuliano.homepulse.mobile.ui.screens.DashboardScreen
import com.giuliano.homepulse.mobile.ui.screens.SettingsScreen

private enum class Destination(
    val route: String,
    @StringRes val label: Int,
    val icon: ImageVector,
) {
    DASHBOARD("dashboard", R.string.nav_dashboard, Icons.Filled.Dashboard),
    ALERTS("alerts", R.string.nav_alerts, Icons.Filled.Notifications),
    ACTIONS("actions", R.string.nav_actions, Icons.Filled.Bolt),
    SETTINGS("settings", R.string.nav_settings, Icons.Filled.Settings),
}

@Composable
fun HomePulseRoot(viewModel: MainViewModel = viewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val navController = rememberNavController()
    val backStackEntry by navController.currentBackStackEntryAsState()
    val currentRoute = backStackEntry?.destination?.route
    val snackbar = remember { SnackbarHostState() }

    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        viewModel.refresh()
    }

    LaunchedEffect(state.message) {
        state.message?.let {
            snackbar.showSnackbar(it)
            viewModel.consumeMessage()
        }
    }

    Scaffold(
        snackbarHost = { SnackbarHost(snackbar) },
        bottomBar = {
            NavigationBar {
                Destination.entries.forEach { destination ->
                    NavigationBarItem(
                        selected = currentRoute == destination.route,
                        onClick = {
                            navController.navigate(destination.route) {
                                popUpTo(navController.graph.findStartDestination().id) { saveState = true }
                                launchSingleTop = true
                                restoreState = true
                            }
                        },
                        icon = {
                            val alerts = state.activeAlerts.size
                            BadgedBox(
                                badge = {
                                    if (destination == Destination.ALERTS && alerts > 0) {
                                        Badge { Text(alerts.toString()) }
                                    }
                                },
                            ) {
                                // The visible label already names the item.
                                Icon(destination.icon, contentDescription = null)
                            }
                        },
                        label = { Text(stringResource(destination.label)) },
                    )
                }
            }
        },
    ) { padding ->
        NavHost(
            navController = navController,
            startDestination = Destination.DASHBOARD.route,
            modifier = Modifier.padding(padding),
        ) {
            composable(Destination.DASHBOARD.route) {
                DashboardScreen(
                    state = state,
                    onRefresh = viewModel::refresh,
                    onSelectWindow = viewModel::selectHistoryWindow,
                )
            }
            composable(Destination.ALERTS.route) {
                LaunchedEffect(Unit) { viewModel.loadAlerts() }
                AlertsScreen(state = state, onSnooze = viewModel::snooze)
            }
            composable(Destination.ACTIONS.route) {
                LaunchedEffect(Unit) { viewModel.loadActions() }
                ActionsScreen(state = state, onRunAction = viewModel::runAction)
            }
            composable(Destination.SETTINGS.route) {
                SettingsScreen(
                    state = state,
                    onServerUrlChange = viewModel::onServerUrlChange,
                    onReadTokenChange = viewModel::onReadTokenChange,
                    onActionTokenChange = viewModel::onActionTokenChange,
                    onSave = viewModel::saveSettings,
                    onTest = viewModel::testConnection,
                    onFillMock = viewModel::fillLocalMock,
                )
            }
        }
    }
}
