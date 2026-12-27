package com.giuliano.homepulse.wear.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.giuliano.homepulse.shared.QuickAction
import com.giuliano.homepulse.shared.WearActionRequest
import com.giuliano.homepulse.shared.WearSnapshotPayload
import com.giuliano.homepulse.shared.WearSnoozeRequest
import com.giuliano.homepulse.wear.R
import com.giuliano.homepulse.wear.data.WearCacheStore
import com.giuliano.homepulse.wear.data.WearEvents
import com.giuliano.homepulse.wear.sync.WearMessagingClient
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import java.util.UUID

/** Outcome to announce with haptics and a toast. */
data class WearFeedback(val ok: Boolean, val message: String)

class WearViewModel(application: Application) : AndroidViewModel(application) {

    private val cache = WearCacheStore(application)
    private val client = WearMessagingClient(application)

    val payload: StateFlow<WearSnapshotPayload?> = cache.observe()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), cache.load())

    private var pendingNonce: String? = null
    private val mutablePendingActionId = MutableStateFlow<String?>(null)
    val pendingActionId: StateFlow<String?> = mutablePendingActionId.asStateFlow()

    private val mutableFeedback = MutableSharedFlow<WearFeedback>(extraBufferCapacity = 4)
    val feedback: SharedFlow<WearFeedback> = mutableFeedback.asSharedFlow()

    init {
        viewModelScope.launch {
            WearEvents.results.collect { result ->
                if (result.nonce == pendingNonce) clearPending()
                val fallback = if (result.ok) R.string.result_success else R.string.result_failure
                mutableFeedback.emit(
                    WearFeedback(result.ok, result.message.ifBlank { text(fallback) }),
                )
            }
        }
        viewModelScope.launch { client.hydrateCache() }
    }

    /** [announce] is false for automatic syncs, which should stay silent. */
    fun sync(announce: Boolean) {
        viewModelScope.launch {
            val sent = client.requestSync()
            if (announce) {
                val message = if (sent) R.string.sync_requested else R.string.phone_unreachable
                mutableFeedback.emit(WearFeedback(sent, text(message)))
            }
        }
    }

    fun runAction(action: QuickAction) {
        if (pendingNonce != null) return
        val nonce = UUID.randomUUID().toString()
        pendingNonce = nonce
        mutablePendingActionId.value = action.id
        viewModelScope.launch {
            if (!client.requestAction(WearActionRequest(action.id, action.target, nonce))) {
                clearPending()
                mutableFeedback.emit(WearFeedback(false, text(R.string.phone_unreachable)))
                return@launch
            }
            delay(REPLY_TIMEOUT_MS)
            if (pendingNonce == nonce) {
                clearPending()
                mutableFeedback.emit(WearFeedback(false, text(R.string.phone_no_reply)))
            }
        }
    }

    fun snooze(alertId: String, duration: String) {
        viewModelScope.launch {
            if (!client.snooze(WearSnoozeRequest(alertId, duration))) {
                mutableFeedback.emit(WearFeedback(false, text(R.string.phone_unreachable)))
            }
        }
    }

    private fun clearPending() {
        pendingNonce = null
        mutablePendingActionId.value = null
    }

    private fun text(resId: Int): String = getApplication<Application>().getString(resId)

    private companion object {
        const val REPLY_TIMEOUT_MS = 70_000L
    }
}
