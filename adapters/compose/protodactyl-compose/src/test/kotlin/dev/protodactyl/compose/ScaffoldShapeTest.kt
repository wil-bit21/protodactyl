package dev.protodactyl.compose

import androidx.compose.material3.Text
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34])
class ScaffoldShapeTest {
    @get:Rule
    val protodactyl = ProtodactylCaptureRule(fonts = listOf("Inter"))

    @Test
    fun capture() {
        protodactyl.capture(
            mapOf(
                "default" to { Text("home", fontFamily = androidx.compose.ui.text.font.FontFamily(androidx.compose.ui.text.font.Font(R.font.inter_regular))) },
                "error" to { Text("failed", fontFamily = androidx.compose.ui.text.font.FontFamily(androidx.compose.ui.text.font.Font(R.font.inter_regular))) },
            ),
        )
    }
}
