package com.giuliano.homepulse.mobile.widget

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.action.actionStartActivity
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.provideContent
import androidx.glance.background
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import androidx.glance.unit.ColorProvider
import com.giuliano.homepulse.mobile.MainActivity
import com.giuliano.homepulse.mobile.R
import com.giuliano.homepulse.mobile.data.CachedSnapshot
import com.giuliano.homepulse.mobile.data.db.AppDatabase
import com.giuliano.homepulse.mobile.data.toCached
import com.giuliano.homepulse.mobile.ui.theme.HpColors
import com.giuliano.homepulse.mobile.ui.theme.color
import com.giuliano.homepulse.mobile.ui.theme.labelRes
import com.giuliano.homepulse.shared.formatPercent
import com.giuliano.homepulse.shared.formatTemp
import com.giuliano.homepulse.shared.isHeartbeatStale
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/** Home screen widget fed by the offline cache. */
class HomePulseWidget : GlanceAppWidget() {

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val cached = AppDatabase.get(context).snapshotDao().observeLatest().map { it?.toCached() }
        val initial = cached.first()
        provideContent {
            val current by cached.collectAsState(initial)
            WidgetContent(context, current)
        }
    }
}

@Composable
private fun WidgetContent(context: Context, cached: CachedSnapshot?) {
    Column(
        modifier = GlanceModifier
            .fillMaxSize()
            .background(ColorProvider(HpColors.Surface))
            .cornerRadius(16.dp)
            .padding(12.dp)
            .clickable(actionStartActivity<MainActivity>()),
    ) {
        if (cached == null) {
            WidgetText(context.getString(R.string.app_name), HpColors.OnSurface, bold = true)
            WidgetText(context.getString(R.string.widget_no_data), HpColors.Muted)
            return@Column
        }
        val snapshot = cached.snapshot
        Row(modifier = GlanceModifier.fillMaxWidth()) {
            WidgetText(
                "● ${context.getString(snapshot.overallSeverity.labelRes())}",
                snapshot.overallSeverity.color(),
                bold = true,
            )
            WidgetText("  ${snapshot.hostName}", HpColors.OnSurface)
        }
        Spacer(GlanceModifier.height(6.dp))
        WidgetText(
            context.getString(
                R.string.widget_cpu_ram,
                formatPercent(snapshot.host.cpuPct),
                formatPercent(snapshot.host.ramPct),
            ),
            HpColors.OnSurface,
        )
        WidgetText(
            context.getString(
                R.string.widget_temp_disk,
                formatTemp(snapshot.thermal.maxTempC, snapshot.thermal.available),
                formatPercent(snapshot.storage.maxDiskPct),
            ),
            HpColors.OnSurface,
        )
        WidgetText(
            context.getString(R.string.widget_alerts, snapshot.activeAlerts.size),
            if (snapshot.activeAlerts.isEmpty()) HpColors.Muted else HpColors.Amber,
        )
        val time = TIME_FORMAT.format(
            Instant.ofEpochSecond(cached.fetchedAtEpoch).atZone(ZoneId.systemDefault()),
        )
        val stale = isHeartbeatStale(cached.fetchedAtEpoch, System.currentTimeMillis() / 1000, STALE_SECS)
        WidgetText(
            context.getString(if (stale) R.string.widget_stale else R.string.widget_updated, time),
            if (stale) HpColors.Red else HpColors.Muted,
        )
    }
}

@Composable
private fun WidgetText(text: String, color: Color, bold: Boolean = false) {
    Text(
        text = text,
        maxLines = 1,
        style = TextStyle(
            color = ColorProvider(color),
            fontSize = 13.sp,
            fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal,
        ),
    )
}

// Background syncs run every 15 minutes, so the widget tolerates a little more than two periods.
private const val STALE_SECS = 35L * 60
private val TIME_FORMAT: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM HH:mm")
