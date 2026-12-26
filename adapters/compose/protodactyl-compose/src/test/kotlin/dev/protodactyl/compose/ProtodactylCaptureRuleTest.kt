package dev.protodactyl.compose

import android.view.Gravity
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.invisibleToUser
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.compose.ui.window.Popup
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.File
import javax.imageio.ImageIO
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@OptIn(ExperimentalMaterial3Api::class, androidx.compose.ui.ExperimentalComposeUiApi::class)
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34])
class ProtodactylCaptureRuleTest {
    @get:Rule
    val temp = TemporaryFolder()

    private val pixel8 = ProtodactylDevice("pixel-8", 412.0, 915.0, 2.625, "android")

    private fun definesFile(
        dir: File,
        device: ProtodactylDevice = pixel8,
        state: String = "default",
        fonts: List<String> = emptyList(),
        screen: String = "home",
    ): String {
        val json = JSONObject()
        json.put("screen", screen)
        json.put("state", state)
        json.put(
            "device",
            JSONObject()
                .put("id", device.id)
                .put("width", device.width)
                .put("height", device.height)
                .put("density", device.density)
                .put("platform", device.platform),
        )
        json.put("out", dir.absolutePath)
        json.put("fonts", JSONArray(fonts))
        val file = File(temp.root, dir.name + ".defines.json")
        file.writeBytes(json.toString().toByteArray(Charsets.UTF_8))
        return file.absolutePath
    }

    private fun capture(
        dir: File,
        states: Map<String, @Composable () -> Unit>,
        device: ProtodactylDevice = pixel8,
        state: String = "default",
        fonts: List<String> = emptyList(),
    ) {
        ProtodactylCaptureRule(definesFile(dir, device, state, fonts)).capture(states)
    }

    private fun outDir(name: String): File = File(temp.root, name).also { it.mkdirs() }

    private fun png(dir: File) = ImageIO.read(File(dir, "screen.png"))

    private fun captureJson(dir: File) = JSONObject(File(dir, "capture.json").readText(Charsets.UTF_8))

    private fun errorJson(dir: File) = JSONObject(File(dir, "capture-error.json").readText(Charsets.UTF_8))

    private fun flatten(array: JSONArray): List<JSONObject> {
        val out = ArrayList<JSONObject>()
        for (i in 0 until array.length()) {
            val item = array.getJSONObject(i)
            out.add(item)
            out.addAll(flatten(item.getJSONArray("children")))
        }
        return out
    }

    private fun element(dir: File, id: String): JSONObject =
        flatten(captureJson(dir).getJSONArray("elements")).first { it.optString("id") == id }

    private fun assertOpaque(dir: File) {
        val image = png(dir)
        for (y in 0 until image.height) {
            for (x in 0 until image.width) {
                if ((image.getRGB(x, y) ushr 24) != 255) fail("pixel $x,$y is not opaque")
            }
        }
    }

    private fun sizeCase(name: String, device: ProtodactylDevice) {
        val dir = outDir(name)
        capture(dir, mapOf("default" to { Text("hello", modifier = Modifier.testTag("t")) }), device)
        val image = png(dir)
        assertEquals(device.pixelWidth(), image.width)
        assertEquals(device.pixelHeight(), image.height)
        assertOpaque(dir)
        assertEquals(0xFFFFFFFF.toInt(), image.getRGB(image.width - 1, image.height - 1))
    }

    private fun assertRedInside(dir: File, id: String, density: Double) {
        val box = element(dir, id).getJSONArray("bounds")
        val x = box.getDouble(0)
        val y = box.getDouble(1)
        val w = box.getDouble(2)
        val h = box.getDouble(3)
        val image = png(dir)
        for ((fx, fy) in listOf(0.5 to 0.5, 0.1 to 0.1, 0.9 to 0.1, 0.1 to 0.9, 0.9 to 0.9)) {
            val px = ((x + w * fx) * density).toInt()
            val py = ((y + h * fy) * density).toInt()
            assertEquals("pixel $px,$py of $id at bounds $x,$y,$w,$h", 0xFFFF0000.toInt(), image.getRGB(px, py))
        }
        val outside = ((x - 12) * density).toInt()
        if (outside >= 0) {
            val py = ((y + h / 2) * density).toInt()
            assertTrue("left of $id is not red", image.getRGB(outside, py) != 0xFFFF0000.toInt())
        }
    }

    @Test
    fun writes_png_of_device_size() = sizeCase("pixel8", pixel8)

    @Test
    fun png_size_for_density_2_0_device() = sizeCase("d20", ProtodactylDevice("acme-tablet", 800.0, 1280.0, 2.0, "android"))

    @Test
    fun png_size_for_density_1_5_device() = sizeCase("d15", ProtodactylDevice("small", 360.0, 641.0, 1.5, "android"))

    @Test
    fun png_size_for_density_2_2_device() = sizeCase("d22", ProtodactylDevice("odd", 411.0, 891.0, 2.2, "android"))

    @Test
    fun device_qualifiers_reach_the_composition() {
        val dir = outDir("qualifiers")
        var seenWidth = 0
        var seenDpi = 0
        capture(
            dir,
            mapOf(
                "default" to {
                    seenWidth = LocalConfiguration.current.screenWidthDp
                    seenDpi = LocalConfiguration.current.densityDpi
                    Text("x")
                },
            ),
            ProtodactylDevice("acme-tablet", 800.0, 1280.0, 2.0, "android"),
        )
        assertEquals(800, seenWidth)
        assertEquals(320, seenDpi)
    }

    @Test
    fun capture_json_describes_the_screen_and_png_is_named() {
        val dir = outDir("json")
        capture(dir, mapOf("default" to { Text("hello", modifier = Modifier.testTag("greeting")) }))
        val json = captureJson(dir)
        assertEquals("home", json.getString("screen"))
        assertEquals("default", json.getString("state"))
        assertEquals("pixel-8", json.getString("device"))
        assertEquals("screen.png", json.getString("image"))
        assertEquals("hello", element(dir, "greeting").getString("text"))
        val leftovers = dir.list()!!.filter { it.endsWith(".tmp") }
        assertTrue(leftovers.toString(), leftovers.isEmpty())
        assertTrue(File(dir, "capture.json").lastModified() >= File(dir, "screen.png").lastModified())
        assertFalse(File(dir, "capture-error.json").exists())
    }

    @Test
    fun smoke_mode_runs_every_state_and_writes_nothing() {
        val ran = ArrayList<String>()
        ProtodactylCaptureRule(null).capture(
            mapOf(
                "default" to { ran.add("default"); Text("a") },
                "error" to { ran.add("error"); Text("b") },
            ),
        )
        assertEquals(listOf("default", "error"), ran)
    }

    @Test
    fun smoke_mode_surfaces_content_exceptions_without_files() {
        try {
            ProtodactylCaptureRule(null).capture(mapOf("default" to { throw IllegalStateException("smoke boom") }))
            fail("expected an exception")
        } catch (error: Throwable) {
            assertTrue(error.toString(), generateSequence(error) { it.cause }.any { it.message?.contains("smoke boom") == true })
        }
    }

    @Test
    fun unknown_state_fails_with_error_file() {
        val dir = outDir("unknown")
        try {
            capture(dir, mapOf("default" to { Text("a") }, "error" to { Text("b") }), state = "nope")
            fail("expected a failure")
        } catch (failure: ProtodactylCaptureFailure) {
            assertEquals("unknown_state", failure.code)
        }
        val error = errorJson(dir)
        assertEquals("unknown_state", error.getString("code"))
        assertEquals("unknown protodactyl state \"nope\"", error.getString("message"))
        assertEquals("available states: default, error", error.getString("hint"))
        assertTrue(error.has("summary"))
        assertFalse(File(dir, "screen.png").exists())
        assertFalse(File(dir, "capture.json").exists())
    }

    @Test
    fun bad_defines_is_reported() {
        val file = File(temp.root, "broken.json")
        file.writeText("{not json", Charsets.UTF_8)
        try {
            ProtodactylCaptureRule(file.absolutePath).capture(mapOf("default" to { Text("a") }))
            fail("expected a failure")
        } catch (failure: ProtodactylCaptureFailure) {
            assertEquals("bad_defines", failure.code)
            assertTrue(failure.message!!, failure.message!!.startsWith("invalid PROTODACTYL_DEFINES"))
        }
    }

    @Test
    fun bad_defines_missing_device_writes_error_when_out_known() {
        val dir = outDir("nodevice")
        val file = File(temp.root, "nodevice.defines.json")
        file.writeText(
            JSONObject().put("screen", "home").put("state", "default").put("out", dir.absolutePath).toString(),
            Charsets.UTF_8,
        )
        try {
            ProtodactylCaptureRule(file.absolutePath).capture(mapOf("default" to { Text("a") }))
            fail("expected a failure")
        } catch (failure: ProtodactylCaptureFailure) {
            assertEquals("bad_defines", failure.code)
        }
        assertEquals("bad_defines", errorJson(dir).getString("code"))
    }

    @Test
    fun default_family_text_fails_when_mockup_declares_font() {
        val dir = outDir("defaultfont")
        try {
            capture(
                dir,
                mapOf("default" to { Text("Hello brave new world", fontFamily = FontFamily.Default) }),
                fonts = listOf("Inter"),
            )
            fail("expected a failure")
        } catch (failure: ProtodactylCaptureFailure) {
            assertEquals("font_not_applied", failure.code)
        }
        val error = errorJson(dir)
        assertEquals("font_not_applied", error.getString("code"))
        assertEquals("font family \"Inter\" is not applied to text \"Hello brave new world\"", error.getString("message"))
        assertEquals("build a FontFamily from res/font and use it in the theme typography", error.getString("hint"))
        assertTrue(error.getString("summary").contains("Hello brave new world"))
        assertFalse(File(dir, "screen.png").exists())
        assertFalse(File(dir, "capture.json").exists())
    }

    @Test
    fun sans_serif_text_fails_when_mockup_declares_font() {
        val dir = outDir("sansfont")
        try {
            capture(dir, mapOf("default" to { Text("plain", fontFamily = FontFamily.SansSerif) }), fonts = listOf("Inter"))
            fail("expected a failure")
        } catch (failure: ProtodactylCaptureFailure) {
            assertEquals("font_not_applied", failure.code)
        }
    }

    @Test
    fun default_and_sans_serif_pass_when_the_declared_family_is_roboto() {
        val dir = outDir("robotofont")
        capture(
            dir,
            mapOf(
                "default" to {
                    Column {
                        Text("Plain default", fontFamily = FontFamily.Default)
                        Text("Plain sans", fontFamily = FontFamily.SansSerif)
                    }
                },
            ),
            fonts = listOf("Roboto"),
        )
        assertTrue(File(dir, "capture.json").isFile)
    }

    @Test
    fun default_family_passes_when_the_declared_family_is_sans_serif() {
        val dir = outDir("sansdeclared")
        capture(dir, mapOf("default" to { Text("Plain default", fontFamily = FontFamily.Default) }), fonts = listOf("sans-serif"))
        assertTrue(File(dir, "capture.json").isFile)
    }

    @Test
    fun default_family_still_fails_when_the_declared_family_is_inter() {
        val dir = outDir("interstillfails")
        try {
            capture(dir, mapOf("default" to { Text("Plain default", fontFamily = FontFamily.Default) }), fonts = listOf("Inter"))
            fail("expected font_not_applied")
        } catch (failure: ProtodactylCaptureFailure) {
            assertEquals("font_not_applied", failure.code)
        }
    }

    @Test
    fun null_family_text_fails_when_mockup_declares_font() {
        val dir = outDir("nullfont")
        try {
            capture(dir, mapOf("default" to { BasicText("bare") }), fonts = listOf("Inter"))
            fail("expected a failure")
        } catch (failure: ProtodactylCaptureFailure) {
            assertEquals("font_not_applied", failure.code)
        }
    }

    @Test
    fun default_family_passes_when_no_font_is_declared() {
        val dir = outDir("nofonts")
        capture(dir, mapOf("default" to { Text("plain") }))
        assertTrue(File(dir, "capture.json").exists())
    }

    @Test
    fun resource_font_maps_to_family() {
        val dir = outDir("resfont")
        val inter = FontFamily(Font(R.font.inter_semibold, FontWeight.SemiBold))
        capture(dir, mapOf("default" to { Text("Heading", fontFamily = inter, modifier = Modifier.testTag("h")) }), fonts = listOf("Inter"))
        assertEquals("Inter", element(dir, "h").getJSONObject("style").getString("fontFamily"))
    }

    @Test
    fun font_family_with_weights_reports_inter() {
        val dir = outDir("weights")
        val inter = FontFamily(
            Font(R.font.inter_regular, FontWeight.Normal),
            Font(R.font.inter_semibold, FontWeight.SemiBold),
        )
        capture(
            dir,
            mapOf(
                "default" to {
                    Column {
                        Text("Body", fontFamily = inter, modifier = Modifier.testTag("body"))
                        Text("Title", fontFamily = inter, fontWeight = FontWeight.SemiBold, modifier = Modifier.testTag("title"))
                    }
                },
            ),
            fonts = listOf("Inter", "Roboto"),
        )
        assertEquals("Inter", element(dir, "body").getJSONObject("style").getString("fontFamily"))
        val title = element(dir, "title").getJSONObject("style")
        assertEquals("Inter", title.getString("fontFamily"))
        assertEquals(600, title.getInt("fontWeight"))
    }

    @Test
    fun infinite_transition_and_delay_do_not_hang() {
        val content: @Composable () -> Unit = {
            val transition = rememberInfiniteTransition(label = "pulse")
            val pulse by transition.animateFloat(
                initialValue = 0.2f,
                targetValue = 1f,
                animationSpec = infiniteRepeatable(tween(700), RepeatMode.Reverse),
                label = "alpha",
            )
            LaunchedEffect(Unit) { delay(5000) }
            Column {
                Box(Modifier.size(80.dp).alpha(pulse).background(Color.Red).testTag("pulse"))
                CircularProgressIndicator()
                Text("loading", modifier = Modifier.testTag("label"))
            }
        }
        val first = outDir("anim1")
        val second = outDir("anim2")
        capture(first, mapOf("default" to content))
        capture(second, mapOf("default" to content))
        assertTrue(File(first, "screen.png").readBytes().contentEquals(File(second, "screen.png").readBytes()))
        assertEquals(File(first, "capture.json").readText(), File(second, "capture.json").readText())
    }

    @Test
    fun content_exception_writes_error_file_and_rethrows() {
        val dir = outDir("boom")
        var thrown: Throwable? = null
        try {
            capture(dir, mapOf("default" to { throw IllegalStateException("kaboom in content") }))
        } catch (error: Throwable) {
            thrown = error
        }
        assertNotNull(thrown)
        val error = errorJson(dir)
        assertEquals("compose_exception", error.getString("code"))
        assertTrue(error.getString("message"), error.getString("message").contains("kaboom in content"))
        assertTrue(error.getString("hint").isNotEmpty())
        assertTrue(error.getString("summary").contains("kaboom in content"))
        assertFalse(File(dir, "screen.png").exists())
        assertFalse(File(dir, "capture.json").exists())
    }

    @Test
    fun image_resource_is_painted_where_the_image_is() {
        val dir = outDir("image")
        capture(
            dir,
            mapOf(
                "default" to {
                    Box(Modifier.fillMaxSize()) {
                        Image(
                            painterResource(R.drawable.protodactyl_test_square),
                            contentDescription = "square",
                            modifier = Modifier.size(100.dp).testTag("img"),
                        )
                    }
                },
            ),
        )
        assertRedInside(dir, "img", 2.625)
        val image = png(dir)
        assertEquals(0xFFFFFFFF.toInt(), image.getRGB(image.width / 2, image.height / 2))
    }

    @Test
    fun dialog_pixels_line_up_with_reported_bounds() {
        val dir = outDir("dialog")
        capture(
            dir,
            mapOf(
                "default" to {
                    Text("base", modifier = Modifier.testTag("base"))
                    Dialog(onDismissRequest = {}) {
                        Box(Modifier.size(200.dp, 100.dp).background(Color.Red).testTag("dlg"))
                    }
                },
            ),
        )
        assertRedInside(dir, "dlg", 2.625)
        val bounds = element(dir, "dlg").getJSONArray("bounds")
        assertTrue(bounds.toString(), bounds.getDouble(1) > 300 && bounds.getDouble(1) < 600)
    }

    @Test
    fun bottom_gravity_dialog_pixels_sit_at_the_bottom() {
        val dir = outDir("dialogbottom")
        capture(
            dir,
            mapOf(
                "default" to {
                    Dialog(onDismissRequest = {}, properties = DialogProperties(usePlatformDefaultWidth = false)) {
                        (LocalView.current.parent as DialogWindowProvider).window.setGravity(Gravity.BOTTOM)
                        Box(Modifier.size(300.dp, 100.dp).background(Color.Red).testTag("dlg"))
                    }
                },
            ),
        )
        assertRedInside(dir, "dlg", 2.625)
        val bounds = element(dir, "dlg").getJSONArray("bounds")
        assertTrue(bounds.toString(), bounds.getDouble(1) > 780)
        val image = png(dir)
        val centre = image.getRGB(image.width / 2, image.height / 2)
        for (shift in intArrayOf(16, 8, 0)) {
            val channel = (centre shr shift) and 0xFF
            assertTrue("centre channel $channel", Math.abs(channel - 102) <= 3)
        }
    }

    @Test
    fun top_start_popup_pixels_are_not_centred() {
        val dir = outDir("popuptop")
        capture(
            dir,
            mapOf(
                "default" to {
                    Popup(alignment = Alignment.TopStart, offset = IntOffset(50, 60)) {
                        Box(Modifier.size(100.dp, 50.dp).background(Color.Red).testTag("pop"))
                    }
                },
            ),
        )
        assertRedInside(dir, "pop", 2.625)
        val bounds = element(dir, "pop").getJSONArray("bounds")
        assertTrue(bounds.toString(), bounds.getDouble(0) < 40 && bounds.getDouble(1) < 40)
    }

    @Test
    fun bottom_centre_popup_pixels_line_up() {
        val dir = outDir("popupbottom")
        capture(
            dir,
            mapOf(
                "default" to {
                    Popup(alignment = Alignment.BottomCenter) {
                        Box(Modifier.size(100.dp, 50.dp).background(Color.Red).testTag("pop"))
                    }
                },
            ),
        )
        assertRedInside(dir, "pop", 2.625)
        val bounds = element(dir, "pop").getJSONArray("bounds")
        assertTrue(bounds.toString(), bounds.getDouble(1) > 800)
    }

    @Test
    fun modal_bottom_sheet_pixels_line_up() {
        val dir = outDir("sheet")
        capture(
            dir,
            mapOf(
                "default" to {
                    Box(Modifier.fillMaxSize().background(Color.White))
                    ModalBottomSheet(onDismissRequest = {}) {
                        Box(Modifier.fillMaxWidth().height(200.dp).background(Color.Red).testTag("sheet"))
                    }
                },
            ),
        )
        assertRedInside(dir, "sheet", 2.625)
        val bounds = element(dir, "sheet").getJSONArray("bounds")
        assertTrue(bounds.toString(), bounds.getDouble(1) > 450)
    }

    @Test
    fun smoke_mode_fails_on_missing_font() {
        try {
            ProtodactylCaptureRule(null, listOf("Inter")).capture(mapOf("default" to { Text("plain words") }))
            fail("expected a failure")
        } catch (failure: ProtodactylCaptureFailure) {
            assertEquals("font_not_applied", failure.code)
            assertEquals("font family \"Inter\" is not applied to text \"plain words\"", failure.message)
        }
    }

    @Test
    fun smoke_mode_passes_without_defines() {
        val inter = FontFamily(Font(R.font.inter_regular))
        val ran = ArrayList<String>()
        ProtodactylCaptureRule(null, listOf("Inter")).capture(
            mapOf("default" to { ran.add("default"); Text("styled", fontFamily = inter) }),
        )
        assertEquals(listOf("default"), ran)
    }

    @Test
    fun defines_fonts_win_over_constructor_fonts() {
        val dir = outDir("fontswin")
        ProtodactylCaptureRule(definesFile(dir, fonts = emptyList()), listOf("Inter"))
            .capture(mapOf("default" to { Text("plain") }))
        assertTrue(File(dir, "capture.json").exists())
    }

    @Test
    fun failure_names_the_family_actually_missed() {
        val dir = outDir("missed")
        val inter = FontFamily(Font(R.font.inter_regular))
        try {
            capture(
                dir,
                mapOf("default" to { Column { Text("applied", fontFamily = inter); Text("bare words") } }),
                fonts = listOf("Inter", "Roboto"),
            )
            fail("expected a failure")
        } catch (failure: ProtodactylCaptureFailure) {
            assertEquals("font family \"Roboto\" is not applied to text \"bare words\"", failure.message)
        }
    }

    @Test
    fun family_list_considers_every_resource_font() {
        val dir = outDir("famlist")
        val family = FontFamily(Font(R.font.other_regular), Font(R.font.inter_regular))
        capture(dir, mapOf("default" to { Text("mixed", fontFamily = family, modifier = Modifier.testTag("m")) }), fonts = listOf("Inter"))
        assertEquals("Inter", element(dir, "m").getJSONObject("style").getString("fontFamily"))
    }

    @Test
    fun hidden_text_is_not_font_checked() {
        val dir = outDir("hiddenfont")
        capture(
            dir,
            mapOf(
                "default" to {
                    Text("secret words", modifier = Modifier.semantics { invisibleToUser() })
                },
            ),
            fonts = listOf("Inter"),
        )
        assertTrue(File(dir, "capture.json").exists())
    }

    @Test
    fun dialog_dim_is_drawn_behind_the_dialog() {
        val dir = outDir("dim")
        capture(
            dir,
            mapOf(
                "default" to {
                    Dialog(onDismissRequest = {}) { Box(Modifier.size(200.dp, 100.dp).background(Color.Red)) }
                },
            ),
        )
        val pixel = png(dir).getRGB(20, 20) and 0xFF
        assertTrue("dimmed pixel $pixel", Math.abs(pixel - 102) <= 3)
    }

    @Test
    fun popup_without_dim_leaves_the_base_untouched() {
        val dir = outDir("nodim")
        capture(
            dir,
            mapOf(
                "default" to {
                    Popup(alignment = Alignment.BottomCenter) { Box(Modifier.size(100.dp, 50.dp).background(Color.Red)) }
                },
            ),
        )
        assertEquals(0xFFFFFFFF.toInt(), png(dir).getRGB(20, 20))
    }

    @Test
    fun edge_strip_repeats_the_last_pixel() {
        val dir = outDir("edge")
        val dark = Color(0xFF102030)
        capture(dir, mapOf("default" to { Box(Modifier.fillMaxSize().background(dark)) }))
        val image = png(dir)
        assertEquals(1082, image.width)
        assertEquals(2402, image.height)
        for (y in 0 until image.height) assertEquals(0xFF102030.toInt(), image.getRGB(image.width - 1, y))
        for (x in 0 until image.width) assertEquals(0xFF102030.toInt(), image.getRGB(x, image.height - 1))
    }

    @Test
    fun launched_effect_exception_writes_error_file() {
        val dir = outDir("effect")
        var thrown: Throwable? = null
        try {
            capture(dir, mapOf("default" to { LaunchedEffect(Unit) { throw IllegalStateException("effect boom") }; Text("x") }))
        } catch (error: Throwable) {
            thrown = error
        }
        assertNotNull(thrown)
        val error = errorJson(dir)
        assertEquals("compose_exception", error.getString("code"))
        assertTrue(error.getString("message"), error.getString("message").contains("effect boom"))
        assertTrue(error.getString("summary").contains("effect boom"))
        assertFalse(File(dir, "screen.png").exists())
        assertFalse(File(dir, "capture.json").exists())
    }

    @Test
    fun delayed_launched_effect_exception_writes_error_file() {
        val dir = outDir("effect-late")
        var thrown: Throwable? = null
        try {
            capture(
                dir,
                mapOf("default" to { LaunchedEffect(Unit) { delay(100); throw IllegalStateException("late boom") }; Text("x") }),
            )
        } catch (error: Throwable) {
            thrown = error
        }
        assertNotNull(thrown)
        val error = errorJson(dir)
        assertEquals("compose_exception", error.getString("code"))
        assertTrue(error.getString("summary").contains("late boom"))
        assertFalse(File(dir, "screen.png").exists())
        assertFalse(File(dir, "capture.json").exists())
    }

    @Test
    fun unwritable_out_reports_the_original_error() {
        val blocker = File(temp.root, "blocker")
        blocker.writeText("file")
        val dir = File(blocker, "sub")
        try {
            capture(dir, mapOf("default" to { throw IllegalStateException("original kaboom") }))
            fail("expected a failure")
        } catch (error: Throwable) {
            assertTrue(error.toString(), generateSequence(error) { it.cause }.any { it.message?.contains("original kaboom") == true })
        }
        try {
            capture(dir, mapOf("default" to { Text("a") }), state = "nope")
            fail("expected a failure")
        } catch (failure: ProtodactylCaptureFailure) {
            assertEquals("unknown_state", failure.code)
        }
    }
}
