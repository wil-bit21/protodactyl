package dev.protodactyl.example

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import dev.protodactyl.example.ui.theme.ExampleTheme
import dev.protodactyl.example.ui.theme.inter
import protodactyl.tokens.AppColors
import protodactyl.tokens.AppSpacing
import protodactyl.tokens.AppTypography

@Composable
fun HomeScreen() {
    ExampleTheme {
        Column(
            Modifier
                .fillMaxSize()
                .background(AppColors.light.surface)
                .testTag("root")
                .padding(AppSpacing.lg),
            verticalArrangement = Arrangement.spacedBy(AppSpacing.md),
        ) {
            Text(
                "Hi, Sam",
                Modifier.testTag("greeting").semantics { heading() },
                color = AppColors.light.onSurface,
                style = AppTypography.headline.inter(),
            )
        }
    }
}
