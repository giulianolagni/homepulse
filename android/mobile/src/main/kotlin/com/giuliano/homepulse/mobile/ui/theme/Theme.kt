package com.giuliano.homepulse.mobile.ui.theme

import androidx.annotation.StringRes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import com.giuliano.homepulse.mobile.R
import com.giuliano.homepulse.shared.Severity

object HpColors {
    val Background = Color(0xFF0B0F14)
    val Surface = Color(0xFF141B24)
    val SurfaceVariant = Color(0xFF1D2733)
    val OnSurface = Color(0xFFE6EDF3)
    val Muted = Color(0xFF8B98A5)
    val Emerald = Color(0xFF34D399)
    val Amber = Color(0xFFFBBF24)
    val Red = Color(0xFFF87171)
}

fun Severity.color(): Color = when (this) {
    Severity.OK -> HpColors.Emerald
    Severity.WARNING -> HpColors.Amber
    Severity.CRITICAL -> HpColors.Red
}

@StringRes
fun Severity.labelRes(): Int = when (this) {
    Severity.OK -> R.string.severity_ok
    Severity.WARNING -> R.string.severity_warning
    Severity.CRITICAL -> R.string.severity_critical
}

private val HomePulseColorScheme = darkColorScheme(
    primary = HpColors.Emerald,
    onPrimary = HpColors.Background,
    primaryContainer = HpColors.SurfaceVariant,
    onPrimaryContainer = HpColors.Emerald,
    secondary = HpColors.Amber,
    onSecondary = HpColors.Background,
    secondaryContainer = HpColors.SurfaceVariant,
    onSecondaryContainer = HpColors.OnSurface,
    error = HpColors.Red,
    onError = HpColors.Background,
    background = HpColors.Background,
    onBackground = HpColors.OnSurface,
    surface = HpColors.Surface,
    onSurface = HpColors.OnSurface,
    surfaceVariant = HpColors.SurfaceVariant,
    onSurfaceVariant = HpColors.Muted,
    surfaceContainer = HpColors.Surface,
    surfaceContainerHigh = HpColors.SurfaceVariant,
    surfaceContainerHighest = HpColors.SurfaceVariant,
)

@Composable
fun HomePulseTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = HomePulseColorScheme, content = content)
}
