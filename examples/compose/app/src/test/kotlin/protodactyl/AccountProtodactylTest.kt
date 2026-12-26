package protodactyl

import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.protodactyl.compose.ProtodactylCaptureRule
import dev.protodactyl.example.AccountScreen
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34])
class AccountProtodactylTest {
    @get:Rule
    val protodactyl = ProtodactylCaptureRule(fonts = listOf("Inter"))

    @Test
    fun capture() {
        protodactyl.capture(
            mapOf(
                "default" to { AccountScreen() },
            ),
        )
    }
}
