package com.giuliano.homepulse.wear.data

import com.giuliano.homepulse.shared.WearActionResult
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow

/** In-process channel between the listener service and the UI. */
object WearEvents {
    private val mutableResults = MutableSharedFlow<WearActionResult>(extraBufferCapacity = 8)
    val results: SharedFlow<WearActionResult> = mutableResults.asSharedFlow()

    fun publish(result: WearActionResult) {
        mutableResults.tryEmit(result)
    }
}
