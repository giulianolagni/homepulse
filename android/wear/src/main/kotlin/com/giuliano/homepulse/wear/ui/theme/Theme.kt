package com.giuliano.homepulse.wear.ui.theme

import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.wear.compose.material.Colors
import androidx.wear.compose.material.MaterialTheme
import com.giuliano.homepulse.shared.Severity
import com.giuliano.homepulse.wear.R

/** Pure AMOLED black with high contrast status accents. */
object WearPalette {
    val Black = Color(0xFF000000)
    val Surface = Color(0xFF17191C)
    val Muted = Color(0xFFA7B0BA)
    val Emerald = Color(0xFF34D399)
    val Amber = Color(0xFFFBBF24)
    val Red = Color(0xFFFF6B6B)
}

fun Color.argbInt(): Int = toArgb()

fun Severity.color(): Color = when (this) {
    Severity.OK -> WearPalette.Emerald
    Severity.WARNING -> WearPalette.Amber
    Severity.CRITICAL -> WearPalette.Red
}

fun Severity.argbInt(): Int = color().toArgb()

@StringRes
fun Severity.labelRes(): Int = when (this) {
    Severity.OK -> R.string.severity_ok
    Severity.WARNING -> R.string.severity_warning
    Severity.CRITICAL -> R.string.severity_critical
}

private val WearColors = Colors(
    primary = WearPalette.Emerald,
    onPrimary = WearPalette.Black,
    secondary = WearPalette.Amber,
    onSecondary = WearPalette.Black,
    background = WearPalette.Black,
    onBackground = Color.White,
    surface = WearPalette.Surface,
    onSurface = Color.White,
    onSurfaceVariant = WearPalette.Muted,
    error = WearPalette.Red,
    onError = WearPalette.Black,
)

@Composable
fun HomePulseWearTheme(content: @Composable () -> Unit) {
    MaterialTheme(colors = WearColors, content = content)
}
