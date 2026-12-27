package com.giuliano.homepulse.mobile.sync

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.ActivityCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.giuliano.homepulse.mobile.MainActivity
import com.giuliano.homepulse.mobile.R
import com.giuliano.homepulse.shared.AlertItem

/** Critical local notifications: active critical alerts and an unreachable server. */
class Notifier(private val context: Context) {

    private val manager = NotificationManagerCompat.from(context)

    fun createChannel() {
        val channel = NotificationChannel(
            CHANNEL_CRITICAL,
            context.getString(R.string.notification_channel_name),
            NotificationManager.IMPORTANCE_HIGH,
        ).apply { description = context.getString(R.string.notification_channel_description) }
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    }

    fun notifyUnreachable(minutesSinceLastSuccess: Long) {
        post(
            tag = TAG_HEARTBEAT,
            title = context.getString(R.string.notification_unreachable_title),
            text = context.getString(R.string.notification_unreachable_text, minutesSinceLastSuccess),
        )
    }

    fun cancelHeartbeat() {
        manager.cancel(TAG_HEARTBEAT, NOTIFICATION_ID)
    }

    /** Posts one notification per alert and removes those that no longer apply. */
    fun syncCriticalAlerts(alerts: List<AlertItem>) {
        val wanted = alerts.map { TAG_ALERT_PREFIX + it.id }.toSet()
        context.getSystemService(NotificationManager::class.java).activeNotifications
            .mapNotNull { it.tag }
            .filter { it.startsWith(TAG_ALERT_PREFIX) && it !in wanted }
            .forEach { manager.cancel(it, NOTIFICATION_ID) }
        alerts.forEach { alert ->
            post(tag = TAG_ALERT_PREFIX + alert.id, title = alert.title, text = alert.message)
        }
    }

    private fun post(tag: String, title: String, text: String) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ActivityCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        val openApp = PendingIntent.getActivity(
            context,
            0,
            Intent(context, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val notification: Notification = NotificationCompat.Builder(context, CHANNEL_CRITICAL)
            .setSmallIcon(R.drawable.ic_stat_homepulse)
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text))
            .setContentIntent(openApp)
            .setCategory(NotificationCompat.CATEGORY_ALARM)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setOnlyAlertOnce(true)
            .setAutoCancel(true)
            .build()
        try {
            manager.notify(tag, NOTIFICATION_ID, notification)
        } catch (e: SecurityException) {
            // The permission was revoked between the check and the call.
        }
    }

    private companion object {
        const val CHANNEL_CRITICAL = "homepulse_critical"
        const val TAG_HEARTBEAT = "heartbeat"
        const val TAG_ALERT_PREFIX = "alert:"
        const val NOTIFICATION_ID = 1
    }
}
