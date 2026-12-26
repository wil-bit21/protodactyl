package dev.protodactyl.example

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.protodactyl.example.ui.theme.ExampleTheme
import dev.protodactyl.example.ui.theme.inter
import protodactyl.tokens.AppColors
import protodactyl.tokens.AppRadius
import protodactyl.tokens.AppSpacing
import protodactyl.tokens.AppTypography

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AccountScreen() {
    val colors = AppColors.light
    ExampleTheme {
        Scaffold(
            modifier = Modifier.testTag("root"),
            containerColor = colors.surface,
            topBar = {
                TopAppBar(
                    title = {
                        Text(
                            "Account",
                            Modifier.testTag("appbar-title").semantics { heading() },
                            style = AppTypography.label.inter(),
                        )
                    },
                    modifier = Modifier.testTag("appbar"),
                    colors = TopAppBarDefaults.topAppBarColors(
                        containerColor = colors.surface,
                        scrolledContainerColor = colors.surface,
                        titleContentColor = colors.onSurface,
                    ),
                )
            },
        ) { padding ->
            Column(
                Modifier
                    .fillMaxSize()
                    .padding(padding)
                    .background(colors.surface)
                    .testTag("body")
                    .padding(AppSpacing.lg),
                verticalArrangement = Arrangement.spacedBy(AppSpacing.md),
            ) {
                Image(
                    painterResource(R.drawable.avatar),
                    contentDescription = "Profile photo",
                    modifier = Modifier.size(64.dp).testTag("avatar"),
                )
                OutlinedTextField(
                    value = "",
                    onValueChange = {},
                    modifier = Modifier.fillMaxWidth().testTag("email"),
                    label = { Text("Email", Modifier.testTag("email.label")) },
                    isError = true,
                    supportingText = { Text("Enter a valid email", Modifier.testTag("email.helper")) },
                    singleLine = true,
                    shape = RoundedCornerShape(AppRadius.md),
                )
                ListItem(
                    headlineContent = { Text("Pro plan", Modifier.testTag("plan-title"), style = AppTypography.body.inter()) },
                    supportingContent = { Text("Renews on 1 January", Modifier.testTag("plan-subtitle"), style = AppTypography.body.inter()) },
                    modifier = Modifier.fillMaxWidth().testTag("plan"),
                    colors = ListItemDefaults.colors(containerColor = colors.surface, headlineColor = colors.onSurface, supportingColor = colors.onSurface),
                )
                Text(
                    "Typeset in Inter",
                    Modifier.testTag("footnote"),
                    color = colors.onSurface,
                    style = AppTypography.body.inter(),
                )
                Box(Modifier.weight(1f).fillMaxWidth().testTag("spacer"))
                Button(
                    onClick = {},
                    modifier = Modifier.fillMaxWidth().height(48.dp).testTag("save"),
                    shape = RoundedCornerShape(AppRadius.md),
                    contentPadding = PaddingValues(horizontal = 20.dp),
                ) {
                    Text("Save changes", Modifier.testTag("save.label"), style = AppTypography.label.inter())
                }
            }
        }
    }
}
