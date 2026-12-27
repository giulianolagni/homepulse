package com.giuliano.homepulse.mobile.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.giuliano.homepulse.mobile.HomePulseApp
import com.giuliano.homepulse.mobile.R
import com.giuliano.homepulse.mobile.data.ApiConfig
import com.giuliano.homepulse.mobile.data.HomePulseApiClient
import com.giuliano.homepulse.mobile.describeError
import com.giuliano.homepulse.shared.AlertItem
import com.giuliano.homepulse.shared.HistoryPoint
import com.giuliano.homepulse.shared.QuickAction
import com.giuliano.homepulse.shared.SnapshotResponse
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import java.io.IOException
import java.util.UUID

data class ActionFeedback(val label: String, val ok: Boolean, val message: String)

data class UiState(
    val snapshot: SnapshotResponse? = null,
    val fetchedAtEpoch: Long = 0,
    val isRefreshing: Boolean = false,
    val error: String? = null,
    val historyWindow: String = "1h",
    val history: List<HistoryPoint> = emptyList(),
    /** Null while unknown or when the Wearable API is unavailable. */
    val watches: List<String>? = null,
    val activeAlerts: List<AlertItem> = emptyList(),
    val recentAlerts: List<AlertItem> = emptyList(),
    val actions: List<QuickAction> = emptyList(),
    val runningActionId: String? = null,
    val actionFeedback: ActionFeedback? = null,
    val message: String? = null,
    val serverUrl: String = "",
    val readToken: String = "",
    val actionToken: String = "",
    val isTesting: Boolean = false,
    val testResult: String? = null,
    val settingsPersistent: Boolean = true,
    val mockMode: Boolean = false,
)

class MainViewModel(application: Application) : AndroidViewModel(application) {

    private val app = application as HomePulseApp
    private val repository = app.repository
    private val settings = repository.settings

    private val mutableState = MutableStateFlow(
        UiState(
            serverUrl = settings.serverUrl,
            readToken = settings.readToken,
            actionToken = settings.actionToken,
            settingsPersistent = settings.isPersistent,
            mockMode = settings.mockHint,
        ),
    )
    val state: StateFlow<UiState> = mutableState.asStateFlow()

    private var historyJob: Job? = null

    init {
        viewModelScope.launch {
            repository.cached.collect { cached ->
                mutableState.update { current ->
                    if (cached == null) {
                        current.copy(
                            snapshot = null,
                            fetchedAtEpoch = 0,
                            history = emptyList(),
                            activeAlerts = emptyList(),
                            recentAlerts = emptyList(),
                            actions = emptyList(),
                            mockMode = false,
                        )
                    } else {
                        current.copy(
                            snapshot = cached.snapshot,
                            fetchedAtEpoch = cached.fetchedAtEpoch,
                            mockMode = cached.snapshot.mockMode,
                            // The cached window is only shown until the selected one is loaded.
                            history = if (current.history.isEmpty() &&
                                cached.history?.window == current.historyWindow
                            ) {
                                cached.history.points
                            } else {
                                current.history
                            },
                            activeAlerts = cached.snapshot.activeAlerts,
                            actions = current.actions.ifEmpty { cached.snapshot.quickActions },
                        )
                    }
                }
            }
        }
    }

    fun refresh() {
        viewModelScope.launch {
            val watches = repository.connectedWatches()
            mutableState.update { it.copy(watches = watches) }
        }
        if (!settings.isConfigured || mutableState.value.isRefreshing) return
        mutableState.update { it.copy(isRefreshing = true, error = null) }
        viewModelScope.launch {
            try {
                repository.refresh()
                loadHistory(mutableState.value.historyWindow)
                loadAlerts()
                loadActions()
            } catch (e: IOException) {
                mutableState.update { it.copy(error = app.describeError(e)) }
            } finally {
                mutableState.update { it.copy(isRefreshing = false) }
            }
        }
    }

    fun selectHistoryWindow(window: String) {
        mutableState.update { it.copy(historyWindow = window, history = emptyList()) }
        loadHistory(window)
    }

    private fun loadHistory(window: String) {
        historyJob?.cancel()
        historyJob = viewModelScope.launch {
            try {
                val history = repository.history(window)
                mutableState.update { it.copy(history = history.points) }
            } catch (e: IOException) {
                mutableState.update { it.copy(error = app.describeError(e)) }
            }
        }
    }

    fun loadAlerts() {
        if (!settings.isConfigured) return
        viewModelScope.launch {
            try {
                val alerts = repository.alerts()
                mutableState.update {
                    it.copy(activeAlerts = alerts.active, recentAlerts = alerts.recent)
                }
            } catch (e: IOException) {
                mutableState.update { it.copy(error = app.describeError(e)) }
            }
        }
    }

    fun loadActions() {
        if (!settings.isConfigured) return
        viewModelScope.launch {
            try {
                val actions = repository.actions()
                mutableState.update { it.copy(actions = actions) }
            } catch (e: IOException) {
                mutableState.update { it.copy(error = app.describeError(e)) }
            }
        }
    }

    fun snooze(alertId: String, duration: String) {
        viewModelScope.launch {
            val message = try {
                repository.snooze(alertId, duration)
                app.getString(R.string.alert_snoozed, duration)
            } catch (e: IOException) {
                app.describeError(e)
            }
            mutableState.update { it.copy(message = message) }
            refresh()
            loadAlerts()
        }
    }

    fun runAction(action: QuickAction) {
        if (mutableState.value.runningActionId != null) return
        mutableState.update { it.copy(runningActionId = action.id, actionFeedback = null) }
        val nonce = UUID.randomUUID().toString()
        viewModelScope.launch {
            val feedback = try {
                val response = repository.runAction(action.id, nonce, "mobile")
                ActionFeedback(action.label, response.ok, response.message.ifBlank { response.status })
            } catch (e: IOException) {
                ActionFeedback(action.label, false, app.describeError(e))
            }
            mutableState.update { it.copy(runningActionId = null, actionFeedback = feedback) }
            refresh()
        }
    }

    fun consumeMessage() {
        mutableState.update { it.copy(message = null) }
    }

    fun onServerUrlChange(value: String) {
        mutableState.update { it.copy(serverUrl = value, testResult = null) }
    }

    fun onReadTokenChange(value: String) {
        mutableState.update { it.copy(readToken = value, testResult = null) }
    }

    fun onActionTokenChange(value: String) {
        mutableState.update { it.copy(actionToken = value, testResult = null) }
    }

    fun fillLocalMock() {
        mutableState.update {
            it.copy(
                serverUrl = LOCAL_MOCK_URL,
                readToken = LOCAL_MOCK_READ_TOKEN,
                actionToken = LOCAL_MOCK_ACTION_TOKEN,
                testResult = null,
            )
        }
    }

    fun saveSettings() {
        val config = enteredConfig()
        if (!isAllowedUrl(config.baseUrl)) {
            mutableState.update { it.copy(message = app.getString(R.string.error_invalid_url)) }
            return
        }
        viewModelScope.launch {
            repository.saveSettings(config)
            mutableState.update {
                it.copy(message = app.getString(R.string.settings_saved), error = null)
            }
            refresh()
        }
    }

    fun testConnection() {
        val config = enteredConfig()
        if (!isAllowedUrl(config.baseUrl)) {
            mutableState.update { it.copy(testResult = app.getString(R.string.error_invalid_url)) }
            return
        }
        mutableState.update { it.copy(isTesting = true, testResult = null) }
        viewModelScope.launch {
            val client = HomePulseApiClient({ config })
            val result = try {
                val started = System.nanoTime()
                val health = client.health()
                val latencyMs = (System.nanoTime() - started) / 1_000_000
                val summary = app.getString(
                    R.string.test_success,
                    health.status,
                    health.version,
                    latencyMs,
                )
                val tokenCheck = try {
                    client.actions()
                    app.getString(R.string.test_token_ok)
                } catch (e: IOException) {
                    app.describeError(e)
                }
                "$summary\n$tokenCheck"
            } catch (e: IOException) {
                app.describeError(e)
            }
            mutableState.update { it.copy(isTesting = false, testResult = result) }
        }
    }

    private fun enteredConfig() = mutableState.value.let {
        ApiConfig(it.serverUrl.trim(), it.readToken.trim(), it.actionToken.trim())
    }

    /** HTTPS anywhere; plain HTTP only towards the phone itself or the emulator host. */
    private fun isAllowedUrl(url: String): Boolean {
        val parsed = url.toHttpUrlOrNull() ?: return false
        return parsed.isHttps || parsed.host in CLEARTEXT_HOSTS
    }

    private companion object {
        const val LOCAL_MOCK_URL = "http://127.0.0.1:7373"
        const val LOCAL_MOCK_READ_TOKEN = "mock-read-token"
        const val LOCAL_MOCK_ACTION_TOKEN = "mock-action-token"
        val CLEARTEXT_HOSTS = setOf("127.0.0.1", "localhost", "10.0.2.2")
    }
}
