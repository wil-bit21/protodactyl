package protodactyl

import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.protodactyl.compose.ProtodactylCaptureRule
import dev.protodactyl.example.LoginScreen
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34])
class LoginProtodactylTest {
    @get:Rule
    val protodactyl = ProtodactylCaptureRule(fonts = listOf("Inter"))

    @Test
    fun capture() {
        protodactyl.capture(
            mapOf(
                "default" to { LoginScreen() },
                "error" to { LoginScreen(emailError = "Enter a valid email") },
                "loading" to { LoginScreen(loading = true) },
            ),
        )
    }
}
