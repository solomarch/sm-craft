package dev.solocraft.mobile

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

object Penumbra {
    val Bg = Color(0xFF080A10)
    val Panel = Color(0xFF0F1420)
    val Panel2 = Color(0xFF161D2E)
    val Border = Color(0xFF232C42)
    val Accent = Color(0xFF38BDF8)
    val AccentInk = Color(0xFF041826)
    val Text = Color(0xFFF3F1EB)
    val Muted = Color(0xFF94A3B8)
    val Ok = Color(0xFF22C55E)
    val Danger = Color(0xFFEF4444)
    val Warn = Color(0xFFF59E0B)
}

private val DarkColors = darkColorScheme(
    primary = Penumbra.Accent,
    onPrimary = Penumbra.AccentInk,
    background = Penumbra.Bg,
    onBackground = Penumbra.Text,
    surface = Penumbra.Panel,
    onSurface = Penumbra.Text,
    surfaceVariant = Penumbra.Panel2,
    onSurfaceVariant = Penumbra.Muted,
    outline = Penumbra.Border,
    error = Penumbra.Danger,
)

@Composable
fun SmCraftTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = DarkColors,
        content = content,
    )
}
