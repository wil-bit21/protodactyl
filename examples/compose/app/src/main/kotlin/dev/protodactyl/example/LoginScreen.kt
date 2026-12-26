package dev.protodactyl.example

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.PasswordVisualTransformation
import dev.protodactyl.example.ui.theme.ExampleTheme
import dev.protodactyl.example.ui.theme.inter
import protodactyl.tokens.AppColors
import protodactyl.tokens.AppRadius
import protodactyl.tokens.AppSpacing
import protodactyl.tokens.AppTypography

@Composable
fun LoginScreen(emailError: String? = null, loading: Boolean = false, onSignIn: () -> Unit = {}) {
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
                "Welcome back",
                Modifier.testTag("title").semantics { heading() },
                color = AppColors.light.onSurface,
                style = AppTypography.headline.inter(),
            )
            OutlinedTextField(
                value = "",
                onValueChange = {},
                modifier = Modifier.fillMaxWidth().testTag("email"),
                label = { Text("Email", Modifier.testTag("email.label")) },
                isError = emailError != null,
                supportingText = emailError?.let { { Text(it, Modifier.testTag("email.helper")) } },
                singleLine = true,
                shape = RoundedCornerShape(AppRadius.md),
            )
            OutlinedTextField(
                value = "",
                onValueChange = {},
                modifier = Modifier.fillMaxWidth().testTag("password"),
                label = { Text("Password", Modifier.testTag("password.label")) },
                visualTransformation = PasswordVisualTransformation(),
                singleLine = true,
                shape = RoundedCornerShape(AppRadius.md),
            )
            Box(Modifier.weight(1f).fillMaxWidth().testTag("spacer"))
            Button(
                onClick = onSignIn,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(48.dp)
                    .testTag("submit"),
                enabled = !loading,
                shape = RoundedCornerShape(AppRadius.md),
                colors = ButtonDefaults.buttonColors(
                    disabledContainerColor = AppColors.light.primaryDisabled,
                    disabledContentColor = AppColors.light.onPrimary,
                ),
                contentPadding = PaddingValues(horizontal = 20.dp),
            ) {
                Text(if (loading) "Signing in…" else "Sign in", Modifier.testTag("submit.label"), style = AppTypography.label.inter())
            }
        }
    }
}
