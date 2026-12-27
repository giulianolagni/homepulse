package com.giuliano.homepulse.mobile.sync

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.giuliano.homepulse.mobile.HomePulseApp
import com.giuliano.homepulse.mobile.data.ApiException
import com.giuliano.homepulse.shared.criticalAlertsToNotify
import com.giuliano.homepulse.shared.isHeartbeatStale
import java.io.IOException
import java.util.concurrent.TimeUnit

/**
 * Periodic background sync. A successful [com.giuliano.homepulse.mobile.data.HomePulseRepository.refresh]
 * already updates the cache, the watch and the widget; this adds the notifications.
 */
class SyncWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {

    override suspend fun doWork(): Result {
        val repository = (applicationContext as HomePulseApp).repository
        if (!repository.settings.isConfigured) return Result.success()
        val notifier = Notifier(applicationContext)
        try {
            val snapshot = repository.refresh()
            notifier.cancelHeartbeat()
            val alerts = try {
                repository.alerts().active
            } catch (e: IOException) {
                snapshot.activeAlerts
            }
            notifier.syncCriticalAlerts(criticalAlertsToNotify(alerts, nowEpochSecs()))
        } catch (e: IOException) {
            val lastSuccess = repository.settings.lastSuccessEpoch
            val now = nowEpochSecs()
            // A server that never answered is a setup problem, not an outage.
            if (isUnreachable(e) && lastSuccess > 0 && isHeartbeatStale(lastSuccess, now)) {
                notifier.notifyUnreachable((now - lastSuccess) / 60)
            }
        }
        return Result.success()
    }

    private fun nowEpochSecs(): Long = System.currentTimeMillis() / 1000

    /** A refused token or an unexpected body still mean that the server answered. */
    private fun isUnreachable(error: IOException): Boolean {
        if (error !is ApiException) return true
        return error.reason == ApiException.Reason.NETWORK || error.statusCode in GATEWAY_ERRORS
    }

    companion object {
        private const val UNIQUE_NAME = "homepulse-sync"
        private val GATEWAY_ERRORS = setOf(502, 503, 504)

        fun schedule(context: Context) {
            val request = PeriodicWorkRequestBuilder<SyncWorker>(15, TimeUnit.MINUTES)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork(
                UNIQUE_NAME,
                ExistingPeriodicWorkPolicy.KEEP,
                request,
            )
        }
    }
}
