package protodactyl.tokens

import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

data class AppColorScheme(
    val onPrimary: Color,
    val onSurface: Color,
    val primary: Color,
    val surface: Color,
)

object AppColors {
    val light = AppColorScheme(
        onPrimary = Color(0xFFFFFFFF),
        onSurface = Color(0xFF0F172A),
        primary = Color(0xFF2563EB),
        surface = Color(0xFFFFFFFF),
    )
    val dark = AppColorScheme(
        onPrimary = Color(0xFF0B1220),
        onSurface = Color(0xFFE2E8F0),
        primary = Color(0xFF60A5FA),
        surface = Color(0xFF0B1220),
    )
}

val LocalAppColors = staticCompositionLocalOf { AppColors.light }

val AppColors.onPrimary: Color @Composable get() = LocalAppColors.current.onPrimary
val AppColors.onSurface: Color @Composable get() = LocalAppColors.current.onSurface
val AppColors.primary: Color @Composable get() = LocalAppColors.current.primary
val AppColors.surface: Color @Composable get() = LocalAppColors.current.surface

object AppSpacing {
    val lg = 24.dp
    val md = 16.dp
    val sm = 8.dp
}

object AppRadius {
    val md = 12.dp
}

object AppTypography {
    val body = TextStyle(fontFamily = AppFonts.inter, fontSize = 16.sp, fontWeight = FontWeight(400), lineHeight = 24.sp)
    val headline = TextStyle(fontFamily = AppFonts.inter, fontSize = 24.sp, fontWeight = FontWeight(700), lineHeight = 32.sp)
    val label = TextStyle(fontFamily = AppFonts.inter, fontSize = 16.sp, fontWeight = FontWeight(600), lineHeight = 24.sp)
}

object AppFonts {
    val inter: FontFamily = FontFamily.Default
}
