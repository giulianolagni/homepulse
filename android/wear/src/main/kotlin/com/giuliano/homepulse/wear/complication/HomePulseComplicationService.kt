package com.giuliano.homepulse.wear.complication

import android.app.PendingIntent
import android.content.Intent
import androidx.wear.watchface.complications.data.ComplicationData
import androidx.wear.watchface.complications.data.ComplicationType
import androidx.wear.watchface.complications.data.PlainComplicationText
import androidx.wear.watchface.complications.data.RangedValueComplicationData
import androidx.wear.watchface.complications.data.ShortTextComplicationData
import androidx.wear.watchface.complications.datasource.ComplicationRequest
import androidx.wear.watchface.complications.datasource.SuspendingComplicationDataSourceService
import com.giuliano.homepulse.shared.WearSnapshotPayload
import com.giuliano.homepulse.wear.MainActivity
import com.giuliano.homepulse.wear.R
import com.giuliano.homepulse.wear.data.WearCacheStore
import com.giuliano.homepulse.wear.presentation.complicationModel

/** Watch face complications: overall health as short text, CPU load as a ranged value. */
class HomePulseComplicationService : SuspendingComplicationDataSourceService() {

    override fun getPreviewData(type: ComplicationType): ComplicationData? =
        build(type, WearSnapshotPayload(cpuPct = 35.0, tempC = 48.0, tempAvailable = true))

    override suspend fun onComplicationRequest(request: ComplicationRequest): ComplicationData? =
        build(request.complicationType, WearCacheStore(this).load())

    private fun build(type: ComplicationType, payload: WearSnapshotPayload?): ComplicationData? {
        val model = complicationModel(payload)
        return when (type) {
            ComplicationType.SHORT_TEXT -> ShortTextComplicationData.Builder(
                text = plain(model.shortText),
                contentDescription = plain(
                    getString(R.string.complication_description, model.shortText),
                ),
            )
                .setTapAction(openApp())
                .build()

            ComplicationType.RANGED_VALUE -> RangedValueComplicationData.Builder(
                value = model.cpuValue,
                min = 0f,
                max = 100f,
                contentDescription = plain(
                    getString(R.string.complication_description, model.cpuText),
                ),
            )
                .setText(plain(model.cpuText))
                .setTitle(plain(getString(R.string.metric_cpu)))
                .setTapAction(openApp())
                .build()

            else -> null
        }
    }

    private fun plain(text: String) = PlainComplicationText.Builder(text).build()

    private fun openApp(): PendingIntent = PendingIntent.getActivity(
        this,
        0,
        Intent(this, MainActivity::class.java),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
}
