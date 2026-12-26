package dev.protodactyl.compose

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Rect
import android.view.View
import android.view.WindowManager
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.core.app.ApplicationProvider
import java.io.ByteArrayOutputStream
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.rules.TestRule
import org.junit.runner.Description
import org.junit.runners.model.Statement
import kotlin.math.roundToInt
import org.robolectric.RuntimeEnvironment

const val DEFINES_ENV = "PROTODACTYL_DEFINES"
const val CODE_BAD_DEFINES = "bad_defines"
const val CODE_UNKNOWN_STATE = "unknown_state"
const val CODE_FONT_NOT_APPLIED = "font_not_applied"
const val CODE_COMPOSE_EXCEPTION = "compose_exception"
const val CODE_HARNESS_ERROR = "harness_error"

const val FONT_HINT = "build a FontFamily from res/font and use it in the theme typography"
const val DEFINES_HINT = "run the capture through protodactyl capture compose"
const val COMPOSE_HINT =
    "fix the exception thrown while composing the screen; use fake data and create providers inside the state content"
const val HARNESS_HINT =
    "the capture stopped on an unexpected error; see the summary and fix the screen or its test file"

const val SETTLE_MILLIS = 300L

class ProtodactylCaptureFailure(
    val code: String,
    message: String,
    val hint: String,
    val summary: String,
) : RuntimeException(message) {
    fun toJson(): JSONObject = JSONObject()
        .put("code", code)
        .put("message", message ?: "")
        .put("hint", hint)
        .put("summary", summary)
}

data class ProtodactylDefines(
    val screen: String,
    val state: String,
    val device: ProtodactylDevice,
    val out: File,
    val fonts: List<String>,
)

private class DefinesProblem(val failure: ProtodactylCaptureFailure, val out: File?) : RuntimeException()

private fun badDefines(message: String, out: File?): DefinesProblem = DefinesProblem(
    ProtodactylCaptureFailure(CODE_BAD_DEFINES, "invalid $DEFINES_ENV: $message", DEFINES_HINT, ""),
    out,
)

private fun parseDefines(path: String): ProtodactylDefines {
    val json = try {
        JSONObject(File(path).readText(Charsets.UTF_8))
    } catch (error: Exception) {
        throw badDefines((error.message ?: error.toString()).lineSequence().first(), null)
    }
    val out = json.optString("out", "").ifEmpty { null }?.let { File(it) }
    fun text(source: JSONObject, key: String): String {
        val value = source.opt(key)
        if (value is String && value.isNotEmpty()) return value
        throw badDefines("needs a string \"$key\"", out)
    }
    fun number(source: JSONObject, key: String): Double {
        val value = source.opt(key)
        if (value is Number && value.toDouble() > 0 && value.toDouble().isFinite()) return value.toDouble()
        throw badDefines("needs a positive number \"$key\"", out)
    }
    val deviceJson = json.optJSONObject("device") ?: throw badDefines("needs an object \"device\"", out)
    val device = ProtodactylDevice(
        id = text(deviceJson, "id"),
        width = number(deviceJson, "width"),
        height = number(deviceJson, "height"),
        density = number(deviceJson, "density"),
        platform = text(deviceJson, "platform"),
    )
    val fontsJson = json.optJSONArray("fonts") ?: JSONArray()
    val fonts = (0 until fontsJson.length()).map { fontsJson.optString(it, "") }.filter { it.isNotEmpty() }
    return ProtodactylDefines(
        screen = text(json, "screen"),
        state = text(json, "state"),
        device = device,
        out = out ?: throw badDefines("needs a string \"out\"", null),
        fonts = fonts,
    )
}

private fun firstLine(text: String): String = text.trim().lineSequence().firstOrNull()?.trim().orEmpty()

private fun rootCause(error: Throwable): Throwable {
    var current = error
    val seen = HashSet<Throwable>()
    while (current.cause != null && seen.add(current)) current = current.cause!!
    return current
}

private fun summaryOf(error: Throwable): String {
    val lines = ArrayList<String>()
    lines.addAll(error.toString().trim().lines().take(10))
    val cause = rootCause(error)
    if (cause !== error) lines.add("caused by: ${cause}")
    lines.addAll(cause.stackTrace.take(20).map { "  at $it" })
    return lines.joinToString("\n")
}

private fun writeFailure(out: File, failure: ProtodactylCaptureFailure) {
    val text = failure.toJson().toString(2).replace("\\/", "/") + "\n"
    writeBytesAtomic(File(out, "capture-error.json"), text.toByteArray(Charsets.UTF_8))
}

private fun safeWriteFailure(out: File?, failure: ProtodactylCaptureFailure) {
    if (out == null) return
    try {
        writeFailure(out, failure)
    } catch (error: Throwable) {
        System.err.println("protodactyl: could not write capture-error.json: $error")
    }
}

class ProtodactylCaptureRule(
    private val definesPath: String? = System.getenv(DEFINES_ENV)?.ifEmpty { null },
    private val fonts: List<String> = emptyList(),
) : TestRule {
    override fun apply(base: Statement, description: Description): Statement = object : Statement() {
        override fun evaluate() {
            if (definesPath != null) {
                runCatching { parseDefines(definesPath) }.getOrNull()?.let { applyDevice(it.device) }
            }
            base.evaluate()
        }
    }

    private fun applyDevice(device: ProtodactylDevice) {
        RuntimeEnvironment.setQualifiers(device.qualifiers())
    }

    fun capture(states: Map<String, @Composable () -> Unit>) {
        if (definesPath == null) {
            for ((_, content) in states) runState(content, null, fonts)
            return
        }
        val defines = try {
            parseDefines(definesPath)
        } catch (problem: DefinesProblem) {
            safeWriteFailure(problem.out, problem.failure)
            throw problem.failure
        }
        val content = states[defines.state]
        if (content == null) {
            val failure = ProtodactylCaptureFailure(
                CODE_UNKNOWN_STATE,
                "unknown protodactyl state \"${defines.state}\"",
                "available states: ${states.keys.sorted().joinToString(", ")}",
                "",
            )
            safeWriteFailure(defines.out, failure)
            throw failure
        }
        applyDevice(defines.device)
        runState(content, defines, defines.fonts)
    }

    private fun runState(content: @Composable () -> Unit, defines: ProtodactylDefines?, fonts: List<String>) {
        val rule = createComposeRule()
        val statement = object : Statement() {
            override fun evaluate() = settleAndCapture(rule, content, defines, fonts)
        }
        rule.apply(statement, Description.createTestDescription(ProtodactylCaptureRule::class.java, "capture")).evaluate()
    }

    private fun settleAndCapture(
        rule: ComposeContentTestRule,
        content: @Composable () -> Unit,
        defines: ProtodactylDefines?,
        fonts: List<String>,
    ) {
        var code = CODE_COMPOSE_EXCEPTION
        var hint = COMPOSE_HINT
        try {
            rule.mainClock.autoAdvance = false
            rule.setContent { Box(Modifier.fillMaxSize().background(Color.White)) { content() } }
            rule.mainClock.advanceTimeBy(SETTLE_MILLIS)
            rule.mainClock.advanceTimeByFrame()
            rule.waitForIdle()
            if (fonts.isNotEmpty()) checkFontsApplied(rule, fonts)
            if (defines != null) {
                code = CODE_HARNESS_ERROR
                hint = HARNESS_HINT
                writeOutputs(rule, defines)
            }
        } catch (failure: ProtodactylCaptureFailure) {
            safeWriteFailure(defines?.out, failure)
            throw failure
        } catch (error: Throwable) {
            val failure = ProtodactylCaptureFailure(code, firstLine(rootCause(error).message ?: error.toString()), hint, summaryOf(error))
            safeWriteFailure(defines?.out, failure)
            throw error
        }
    }

    private fun checkFontsApplied(rule: ComposeContentTestRule, fonts: List<String>) {
        val resources = ApplicationProvider.getApplicationContext<android.content.Context>().resources
        val report = findUnappliedFonts(semanticsRoots(rule), resourceFontNamer(resources, fonts), fonts)
        val missing = report.unapplied
        if (missing.isEmpty()) return
        val missed = fonts.firstOrNull { normalizeFamily(it) !in report.applied } ?: fonts.first()
        val summary = missing.take(10).joinToString("\n") { "\"${firstWords(it.text)}\" uses ${it.family}" } +
            "\ndeclared families: ${fonts.joinToString(", ")}"
        throw ProtodactylCaptureFailure(
            CODE_FONT_NOT_APPLIED,
            "font family \"$missed\" is not applied to text \"${firstWords(missing.first().text)}\"",
            FONT_HINT,
            summary,
        )
    }

    private fun writeOutputs(rule: ComposeContentTestRule, defines: ProtodactylDefines) {
        val device = defines.device
        val resources = ApplicationProvider.getApplicationContext<android.content.Context>().resources
        val elements = walkSemantics(rule, resourceFontNamer(resources, defines.fonts))
        val png = renderPng(rule, device)
        writeBytesAtomic(File(defines.out, "screen.png"), png)
        writeCapture(File(defines.out, "capture.json"), buildCapture(defines.screen, defines.state, device, elements))
    }

    private fun renderPng(rule: ComposeContentTestRule, device: ProtodactylDevice): ByteArray {
        val bitmap = Bitmap.createBitmap(device.pixelWidth(), device.pixelHeight(), Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(android.graphics.Color.WHITE)
        val placements = rootPlacements(rule)
        val roots = rule.onAllNodes(isRoot(), useUnmergedTree = true)
        for ((index, placement) in placements.withIndex()) {
            if (index == 0) {
                val image = roots[0].captureToImage().asAndroidBitmap()
                canvas.drawBitmap(image, 0f, 0f, null)
                fillEdges(canvas, image, bitmap)
            } else {
                dimAmount(placement.view.rootView)?.let { canvas.drawColor(android.graphics.Color.argb((it * 255f).roundToInt(), 0, 0, 0)) }
                val layer = drawWindow(rule, placement.view.rootView)
                canvas.drawBitmap(layer, placement.frame.x, placement.frame.y, null)
            }
        }
        val stream = ByteArrayOutputStream()
        check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, stream)) { "PNG encoding failed" }
        return stream.toByteArray()
    }

    private fun dimAmount(decor: View): Float? {
        val params = decor.layoutParams as? WindowManager.LayoutParams ?: return null
        if (params.flags and WindowManager.LayoutParams.FLAG_DIM_BEHIND == 0) return null
        return params.dimAmount.takeIf { it > 0f }
    }

    private fun fillEdges(canvas: Canvas, image: Bitmap, target: Bitmap) {
        if (image.width < target.width) {
            canvas.drawBitmap(
                image,
                Rect(image.width - 1, 0, image.width, image.height),
                Rect(image.width, 0, target.width, image.height),
                null,
            )
        }
        if (image.height < target.height) {
            canvas.drawBitmap(
                image,
                Rect(0, image.height - 1, image.width, image.height),
                Rect(0, image.height, image.width, target.height),
                null,
            )
            if (image.width < target.width) {
                canvas.drawBitmap(
                    image,
                    Rect(image.width - 1, image.height - 1, image.width, image.height),
                    Rect(image.width, image.height, target.width, target.height),
                    null,
                )
            }
        }
    }

    private fun drawWindow(rule: ComposeContentTestRule, view: View): Bitmap {
        val layer = Bitmap.createBitmap(view.width.coerceAtLeast(1), view.height.coerceAtLeast(1), Bitmap.Config.ARGB_8888)
        rule.runOnUiThread { view.draw(Canvas(layer)) }
        return layer
    }
}
