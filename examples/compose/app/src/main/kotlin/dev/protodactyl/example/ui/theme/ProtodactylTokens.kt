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
    val error: Color,
    val onPrimary: Color,
    val onSurface: Color,
    val onSurfaceVariant: Color,
    val outline: Color,
    val primary: Color,
    val primaryDisabled: Color,
    val surface: Color,
)

object AppColors {
    val light = AppColorScheme(
        error = Color(0xFFB3261E),
        onPrimary = Color(0xFFFFFFFF),
        onSurface = Color(0xFF0F172A),
        onSurfaceVariant = Color(0xFF49454F),
        outline = Color(0xFF79747E),
        primary = Color(0xFF2563EB),
        primaryDisabled = Color(0xFFA8C1F7),
        surface = Color(0xFFFFFFFF),
    )
    val dark = AppColorScheme(
        error = Color(0xFFF2B8B5),
        onPrimary = Color(0xFF0B1220),
        onSurface = Color(0xFFE2E8F0),
        onSurfaceVariant = Color(0xFFCAC4D0),
        outline = Color(0xFF938F99),
        primary = Color(0xFF60A5FA),
        primaryDisabled = Color(0xFF2D4D77),
        surface = Color(0xFF0B1220),
    )
}

val LocalAppColors = staticCompositionLocalOf { AppColors.light }

val AppColors.error: Color @Composable get() = LocalAppColors.current.error
val AppColors.onPrimary: Color @Composable get() = LocalAppColors.current.onPrimary
val AppColors.onSurface: Color @Composable get() = LocalAppColors.current.onSurface
val AppColors.onSurfaceVariant: Color @Composable get() = LocalAppColors.current.onSurfaceVariant
val AppColors.outline: Color @Composable get() = LocalAppColors.current.outline
val AppColors.primary: Color @Composable get() = LocalAppColors.current.primary
val AppColors.primaryDisabled: Color @Composable get() = LocalAppColors.current.primaryDisabled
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
