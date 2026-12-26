package dev.protodactyl.example

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import dev.protodactyl.example.ui.theme.ExampleTheme
import dev.protodactyl.example.ui.theme.inter
import protodactyl.tokens.AppColors
import protodactyl.tokens.AppSpacing
import protodactyl.tokens.AppTypography

@Composable
fun PromoBanner() {
    ExampleTheme {
        Column(
            Modifier
                .fillMaxWidth()
                .background(AppColors.light.primary)
                .testTag("banner")
                .padding(AppSpacing.lg),
            verticalArrangement = Arrangement.spacedBy(AppSpacing.sm),
        ) {
            Text(
                "Spring sale",
                Modifier.testTag("promo-title"),
                color = AppColors.light.onPrimary,
                style = AppTypography.headline.inter(),
            )
            Text(
                "Take 20% off your first order",
                Modifier.testTag("promo-body"),
                color = AppColors.light.onPrimary,
                style = AppTypography.body.inter(),
            )
        }
    }
}
