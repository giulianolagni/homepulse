package com.giuliano.homepulse.wear.tile

import androidx.wear.protolayout.ActionBuilders
import androidx.wear.protolayout.ColorBuilders.argb
import androidx.wear.protolayout.DimensionBuilders.dp
import androidx.wear.protolayout.DimensionBuilders.expand
import androidx.wear.protolayout.DimensionBuilders.sp
import androidx.wear.protolayout.LayoutElementBuilders
import androidx.wear.protolayout.ModifiersBuilders
import androidx.wear.protolayout.ResourceBuilders
import androidx.wear.protolayout.TimelineBuilders
import androidx.wear.tiles.RequestBuilders
import androidx.wear.tiles.TileBuilders
import androidx.wear.tiles.TileService
import com.giuliano.homepulse.wear.MainActivity
import com.giuliano.homepulse.wear.R
import com.giuliano.homepulse.wear.data.WearCacheStore
import com.giuliano.homepulse.wear.presentation.TileModel
import com.giuliano.homepulse.wear.presentation.tileModel
import com.giuliano.homepulse.wear.sync.WearMessagingClient
import com.giuliano.homepulse.wear.ui.theme.WearPalette
import com.giuliano.homepulse.wear.ui.theme.argbInt
import com.giuliano.homepulse.wear.ui.theme.labelRes
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture

/** Tile with the overall health. Tapping it opens the app; the button asks for a sync. */
class HomePulseTileService : TileService() {

    override fun onTileRequest(
        requestParams: RequestBuilders.TileRequest,
    ): ListenableFuture<TileBuilders.Tile> {
        if (requestParams.currentState.lastClickableId == ID_REFRESH) {
            // The tile is updated again when the phone publishes the new snapshot.
            WearMessagingClient(this).requestSyncInBackground()
        }
        val model = tileModel(WearCacheStore(this).load(), System.currentTimeMillis() / 1000)
        val tile = TileBuilders.Tile.Builder()
            .setResourcesVersion(RESOURCES_VERSION)
            .setFreshnessIntervalMillis(FRESHNESS_MS)
            .setTileTimeline(TimelineBuilders.Timeline.fromLayoutElement(layout(model)))
            .build()
        return Futures.immediateFuture(tile)
    }

    override fun onTileResourcesRequest(
        requestParams: RequestBuilders.ResourcesRequest,
    ): ListenableFuture<ResourceBuilders.Resources> = Futures.immediateFuture(
        ResourceBuilders.Resources.Builder().setVersion(RESOURCES_VERSION).build(),
    )

    private fun layout(model: TileModel?): LayoutElementBuilders.LayoutElement {
        val column = LayoutElementBuilders.Column.Builder()
            .setHorizontalAlignment(LayoutElementBuilders.HORIZONTAL_ALIGN_CENTER)

        if (model == null) {
            column.addContent(text(getString(R.string.app_name), 16f, WearPalette.Emerald.argbInt(), true))
            column.addContent(text(getString(R.string.tile_no_data), 13f, WearPalette.Muted.argbInt()))
        } else {
            val severityColor = model.severity.argbInt()
            column.addContent(text(getString(model.severity.labelRes()), 20f, severityColor, true))
            val subtitle = if (model.stale) getString(R.string.stale_data) else model.hostName
            val subtitleColor = if (model.stale) WearPalette.Amber else WearPalette.Muted
            column.addContent(text(subtitle, 12f, subtitleColor.argbInt()))
            column.addContent(spacer(4f))
            column.addContent(
                text(getString(R.string.tile_metrics, model.cpu, model.ram), 14f, WHITE),
            )
            column.addContent(text(getString(R.string.tile_temp, model.temp), 14f, WHITE))
            column.addContent(
                text(
                    getString(R.string.alerts_count, model.alertCount),
                    14f,
                    if (model.alertCount > 0) severityColor else WearPalette.Muted.argbInt(),
                ),
            )
        }
        column.addContent(spacer(6f))
        column.addContent(refreshButton())

        return LayoutElementBuilders.Box.Builder()
            .setWidth(expand())
            .setHeight(expand())
            .setModifiers(
                ModifiersBuilders.Modifiers.Builder().setClickable(openAppClickable()).build(),
            )
            .addContent(column.build())
            .build()
    }

    private fun text(
        value: String,
        sizeSp: Float,
        color: Int,
        bold: Boolean = false,
    ): LayoutElementBuilders.Text {
        val style = LayoutElementBuilders.FontStyle.Builder()
            .setSize(sp(sizeSp))
            .setColor(argb(color))
        if (bold) style.setWeight(LayoutElementBuilders.FONT_WEIGHT_BOLD)
        return LayoutElementBuilders.Text.Builder()
            .setText(value)
            .setMaxLines(1)
            .setFontStyle(style.build())
            .build()
    }

    private fun spacer(heightDp: Float): LayoutElementBuilders.Spacer =
        LayoutElementBuilders.Spacer.Builder().setHeight(dp(heightDp)).build()

    private fun refreshButton(): LayoutElementBuilders.LayoutElement {
        val clickable = ModifiersBuilders.Clickable.Builder()
            .setId(ID_REFRESH)
            .setOnClick(ActionBuilders.LoadAction.Builder().build())
            .build()
        val background = ModifiersBuilders.Background.Builder()
            .setColor(argb(WearPalette.Surface.argbInt()))
            .setCorner(ModifiersBuilders.Corner.Builder().setRadius(dp(20f)).build())
            .build()
        val padding = ModifiersBuilders.Padding.Builder()
            .setStart(dp(16f))
            .setEnd(dp(16f))
            .setTop(dp(8f))
            .setBottom(dp(8f))
            .build()
        return LayoutElementBuilders.Box.Builder()
            .setModifiers(
                ModifiersBuilders.Modifiers.Builder()
                    .setClickable(clickable)
                    .setBackground(background)
                    .setPadding(padding)
                    .build(),
            )
            .addContent(text(getString(R.string.tile_refresh), 13f, WearPalette.Emerald.argbInt(), true))
            .build()
    }

    private fun openAppClickable(): ModifiersBuilders.Clickable {
        val activity = ActionBuilders.AndroidActivity.Builder()
            .setPackageName(packageName)
            .setClassName(MainActivity::class.java.name)
            .build()
        return ModifiersBuilders.Clickable.Builder()
            .setId(ID_OPEN)
            .setOnClick(ActionBuilders.LaunchAction.Builder().setAndroidActivity(activity).build())
            .build()
    }

    private companion object {
        const val RESOURCES_VERSION = "1"
        const val ID_REFRESH = "refresh"
        const val ID_OPEN = "open"
        const val FRESHNESS_MS = 15L * 60 * 1000
        const val WHITE = 0xFFFFFFFF.toInt()
    }
}
