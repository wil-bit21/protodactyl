package dev.protodactyl.compose

import android.view.Gravity
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.semantics.invisibleToUser
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.compose.ui.window.Popup
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@OptIn(ExperimentalComposeUiApi::class)
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h915dp-420dpi")
class SemanticsWalkerTest {
    @get:Rule
    val rule = createComposeRule()

    private val device = ProtodactylDevice("pixel-8", 412.0, 915.0, 2.625, "android")

    private fun show(content: @Composable () -> Unit) {
        rule.setContent {
            Box(Modifier.fillMaxSize().background(Color.White)) { content() }
        }
        rule.waitForIdle()
    }

    private fun flatten(elements: List<CaptureElement>): List<CaptureElement> =
        elements.flatMap { listOf(it) + flatten(it.children) }

    private fun find(elements: List<CaptureElement>, id: String): CaptureElement? =
        flatten(elements).firstOrNull { it.id == id }

    private fun need(elements: List<CaptureElement>, id: String): CaptureElement =
        find(elements, id) ?: throw AssertionError("no element $id in ${flatten(elements).map { it.id }}")

    private fun assertBounds(expected: List<Double>, actual: List<Double>, tolerance: Double = 0.5) {
        assertEquals(4, actual.size)
        for (i in 0 until 4) {
            assertEquals("bounds[$i] of $actual", expected[i], actual[i], tolerance)
        }
    }

    @Test
    fun tagged_button_bounds_in_dp() {
        show {
            Button(
                onClick = {},
                modifier = Modifier.testTag("submit").padding(24.dp).fillMaxWidth().height(48.dp),
            ) { Text("Go") }
        }
        val submit = need(walkSemantics(rule), "submit")
        assertEquals("button", submit.role)
        assertBounds(listOf(24.0, submit.bounds[1], 364.0, 48.0), submit.bounds)
    }

    @Test
    fun merged_and_unmerged_tags_found() {
        show {
            Button(onClick = {}, modifier = Modifier.testTag("submit")) {
                Text("Sign in", modifier = Modifier.testTag("submit.label"))
            }
        }
        val tree = walkSemantics(rule)
        val submit = need(tree, "submit")
        val label = need(tree, "submit.label")
        assertEquals("button", submit.role)
        assertNull(submit.text)
        assertEquals("Sign in", label.text)
        assertTrue(submit.children.contains(label))
        assertTrue(label.bounds[2] <= submit.bounds[2])
    }

    @Test
    fun plain_text_style_is_exact() {
        show {
            Text(
                "Title",
                fontSize = 20.sp,
                fontWeight = FontWeight.Bold,
                color = Color(0xFF112233),
                modifier = Modifier.testTag("title"),
            )
        }
        val title = need(walkSemantics(rule), "title")
        assertEquals("Text", title.nativeType)
        assertEquals("exact", title.styleSource)
        assertEquals(20.0, title.style["fontSize"] as Double, 0.01)
        assertEquals(700, title.style["fontWeight"])
        assertEquals("#112233", title.style["color"])
    }

    @Test
    fun annotated_span_style_is_exact() {
        show {
            Text(
                buildAnnotatedString {
                    withStyle(SpanStyle(color = Color(0xCCFF0000), fontSize = 22.sp, fontWeight = FontWeight.SemiBold)) {
                        append("Hello")
                    }
                },
                modifier = Modifier.testTag("span"),
            )
        }
        val span = need(walkSemantics(rule), "span")
        assertEquals("exact", span.styleSource)
        assertEquals(22.0, span.style["fontSize"] as Double, 0.01)
        assertEquals(600, span.style["fontWeight"])
        assertEquals("#FF0000CC", span.style["color"])
    }

    @Test
    fun unspecified_size_is_omitted() {
        show { Text("plain", modifier = Modifier.testTag("plain")) }
        val plain = need(walkSemantics(rule), "plain")
        assertFalse(plain.style.containsKey("fontSize"))
        assertFalse(plain.style.containsKey("lineHeight"))
    }

    @Test
    fun lazy_offscreen_absent() {
        show {
            LazyColumn(Modifier.height(100.dp).testTag("list")) {
                items(50) { index -> Text("Row $index", modifier = Modifier.testTag("row$index")) }
            }
        }
        val tree = walkSemantics(rule)
        assertNotNull(find(tree, "row0"))
        assertNull(find(tree, "row49"))
    }

    @Test
    fun collection_node_native_type() {
        show {
            LazyColumn(Modifier.height(100.dp).testTag("list")) {
                items(50) { index -> Text("Row $index", modifier = Modifier.testTag("row$index")) }
            }
        }
        assertEquals("LazyList", need(walkSemantics(rule), "list").nativeType)
    }

    @Test
    fun scrolled_out_nodes_are_dropped() {
        show {
            Column(Modifier.height(100.dp).verticalScroll(rememberScrollState())) {
                for (i in 0 until 30) {
                    Box(Modifier.height(40.dp).fillMaxWidth().testTag("item$i"))
                }
            }
        }
        val tree = walkSemantics(rule)
        assertNotNull(find(tree, "item0"))
        assertNotNull(find(tree, "item1"))
        assertNull(find(tree, "item3"))
        assertNull(find(tree, "item29"))
    }

    @Test
    fun partly_visible_keeps_full_bounds() {
        show {
            Column(Modifier.height(100.dp).verticalScroll(rememberScrollState())) {
                for (i in 0 until 30) {
                    Box(Modifier.height(40.dp).fillMaxWidth().testTag("item$i"))
                }
            }
        }
        val item = need(walkSemantics(rule), "item2")
        assertBounds(listOf(0.0, 80.0, 412.0, 40.0), item.bounds)
    }

    @Test
    fun textfield_value_label_and_error() {
        show {
            OutlinedTextField(
                value = "ab",
                onValueChange = {},
                label = { Text("Email") },
                isError = true,
                supportingText = { Text("Bad email") },
                modifier = Modifier.testTag("email"),
            )
        }
        val tree = walkSemantics(rule)
        val field = need(tree, "email")
        assertEquals("textfield", field.role)
        assertEquals("ab", field.text)
        val all = flatten(tree)
        assertEquals(1, all.count { it.text == "Email" })
        assertEquals(1, all.count { it.text == "Bad email" })
        assertEquals("exact", all.first { it.text == "Bad email" }.styleSource)
    }

    @Test
    fun image_has_role_image_and_null_text() {
        show {
            Image(ImageBitmap(20, 20), contentDescription = "red box", modifier = Modifier.testTag("pic").size(20.dp))
        }
        val pic = need(walkSemantics(rule), "pic")
        assertEquals("image", pic.role)
        assertNull(pic.text)
        assertEquals("none", pic.styleSource)
        assertTrue(pic.style.isEmpty())
    }

    @Test
    fun description_only_node_is_kept_with_null_text() {
        show {
            Image(ImageBitmap(20, 20), contentDescription = "red box", modifier = Modifier.size(20.dp))
        }
        val kept = flatten(walkSemantics(rule)).filter { it.role == "image" }
        assertEquals(1, kept.size)
        assertNull(kept[0].id)
        assertNull(kept[0].text)
    }

    @Test
    fun role_mapping() {
        show {
            Column {
                Box(Modifier.size(20.dp).testTag("sw").semantics { role = Role.Switch })
                Box(Modifier.size(20.dp).testTag("cb").semantics { role = Role.Checkbox })
                Box(Modifier.size(20.dp).testTag("tb").semantics { role = Role.Tab })
                Box(Modifier.size(20.dp).testTag("rb").semantics { role = Role.RadioButton })
                Box(Modifier.size(20.dp).testTag("dd").semantics { role = Role.DropdownList })
                Box(Modifier.size(20.dp).testTag("hd").semantics { heading() })
                Box(Modifier.size(20.dp).testTag("plain"))
            }
        }
        val tree = walkSemantics(rule)
        assertEquals("switch", need(tree, "sw").role)
        assertEquals("checkbox", need(tree, "cb").role)
        assertEquals("tab", need(tree, "tb").role)
        assertEquals("radio", need(tree, "rb").role)
        assertEquals("none", need(tree, "dd").role)
        assertEquals("heading", need(tree, "hd").role)
        assertEquals("none", need(tree, "plain").role)
    }

    @Test
    fun invisible_to_user_is_not_visible() {
        show {
            Box(Modifier.size(20.dp).testTag("ghost").semantics { invisibleToUser() })
            Box(Modifier.size(20.dp).testTag("seen"))
        }
        val tree = walkSemantics(rule)
        assertFalse(need(tree, "ghost").visible)
        assertTrue(need(tree, "seen").visible)
    }

    @Test
    fun dialog_content_is_captured() {
        show {
            Text("base", modifier = Modifier.testTag("base"))
            AlertDialog(
                onDismissRequest = {},
                title = { Text("Delete?", modifier = Modifier.testTag("dlg.title")) },
                confirmButton = {
                    Button(onClick = {}, modifier = Modifier.testTag("dlg.ok")) { Text("OK") }
                },
            )
        }
        val tree = walkSemantics(rule)
        val ids = flatten(tree).map { it.id }
        assertTrue(ids.toString(), ids.containsAll(listOf("base", "dlg.title", "dlg.ok")))
        assertTrue(ids.indexOf("base") < ids.indexOf("dlg.title"))
        assertEquals("button", need(tree, "dlg.ok").role)
    }

    @Test
    fun untagged_root_without_a_dialog_is_one_window() {
        show {
            Text("Title", modifier = Modifier.testTag("title"))
            Button(onClick = {}, modifier = Modifier.testTag("submit")) { Text("Go") }
            Text("Footer", modifier = Modifier.testTag("footer"))
        }
        val tree = walkSemantics(rule)
        assertTrue(tree.toString(), tree.size > 1)
        assertTrue(tree.map { it.window }.toString(), tree.all { it.window == 0 })
    }

    @Test
    fun dialog_elements_are_in_a_later_window() {
        show {
            Text("base", modifier = Modifier.testTag("base"))
            AlertDialog(
                onDismissRequest = {},
                title = { Text("Delete?", modifier = Modifier.testTag("dlg.title")) },
                confirmButton = {
                    Button(onClick = {}, modifier = Modifier.testTag("dlg.ok")) { Text("OK") }
                },
            )
        }
        val tree = walkSemantics(rule)
        assertEquals(0, tree.first { flatten(listOf(it)).any { e -> e.id == "base" } }.window)
        for (id in listOf("dlg.title", "dlg.ok")) {
            val top = tree.first { flatten(listOf(it)).any { e -> e.id == id } }
            assertTrue("$id window ${top.window}", top.window >= 1)
        }
    }

    @Test
    fun window_is_written_to_the_capture_only_when_it_is_not_the_base() {
        val base = CaptureElement(null, "Box", "none", listOf(0.0, 0.0, 1.0, 1.0), null, emptyMap(), "none", true, emptyList())
        val later = base.copy(window = 1)
        val json = buildCapture("s", "default", device, listOf(base, later), image = null, frameworkVersion = null, adapterVersion = "0")
        val elements = json.getJSONArray("elements")
        assertFalse(elements.getJSONObject(0).has("window"))
        assertEquals(1, elements.getJSONObject(1).getInt("window"))
    }

    @Test
    fun dropdown_menu_content_is_captured() {
        show {
            Text("base", modifier = Modifier.testTag("base"))
            DropdownMenu(expanded = true, onDismissRequest = {}) {
                DropdownMenuItem(text = { Text("Item A") }, onClick = {}, modifier = Modifier.testTag("itemA"))
            }
        }
        val tree = walkSemantics(rule)
        assertNotNull(find(tree, "base"))
        assertNotNull(find(tree, "itemA"))
        assertTrue(flatten(tree).any { it.text == "Item A" })
    }

    @Test
    fun hide_from_accessibility_is_not_visible() {
        show {
            Box(Modifier.size(20.dp).testTag("hidden").semantics { hideFromAccessibility() })
        }
        assertFalse(need(walkSemantics(rule), "hidden").visible)
    }

    @Test
    fun hidden_propagates_to_descendants() {
        show {
            Box(Modifier.size(60.dp).testTag("outer").semantics { invisibleToUser() }) {
                Box(Modifier.size(20.dp).testTag("inner"))
            }
            Box(Modifier.size(20.dp).testTag("other"))
        }
        val tree = walkSemantics(rule)
        assertFalse(need(tree, "outer").visible)
        assertFalse(need(tree, "inner").visible)
        assertTrue(need(tree, "other").visible)
    }

    @Test
    fun wrapper_absorbs_same_bounds_child() {
        show {
            Box(Modifier.testTag("wrap")) { Text("hi", fontSize = 18.sp) }
        }
        val tree = walkSemantics(rule)
        val wrap = need(tree, "wrap")
        assertEquals("hi", wrap.text)
        assertEquals("Text", wrap.nativeType)
        assertEquals("exact", wrap.styleSource)
        assertEquals(18.0, wrap.style["fontSize"] as Double, 0.01)
        assertTrue(wrap.children.isEmpty())
        assertEquals(1, flatten(tree).count { it.text == "hi" })
    }

    @Test
    fun wrapper_with_smaller_child_stays_separate() {
        show {
            Box(Modifier.size(120.dp).testTag("wrap")) { Text("hi") }
        }
        val wrap = need(walkSemantics(rule), "wrap")
        assertNull(wrap.text)
        assertEquals(1, wrap.children.size)
        assertEquals("hi", wrap.children[0].text)
    }

    @Test
    fun wrapper_with_two_children_stays_separate() {
        show {
            Column(Modifier.testTag("wrap")) {
                Text("one")
                Text("two")
            }
        }
        val wrap = need(walkSemantics(rule), "wrap")
        assertNull(wrap.text)
        assertEquals(2, wrap.children.size)
    }

    @Test
    fun close_json_tolerates_bounds_drift_only() {
        val base = """{"viewport":{"width":412,"density":2.625},"elements":[{"bounds":[10.0,20.25],"style":{"fontWeight":700,"lineHeight":20},"t":"x","n":null}]}"""
        val a = JSONObject(base)
        assertTrue(jsonClose(a, JSONObject(base.replace("10.0,20.25", "10.3,19.9")), 0.5))
        assertFalse(jsonClose(a, JSONObject(base.replace("10.0,20.25", "10.9,20.25")), 0.5))
        assertFalse(jsonClose(a, JSONObject(base.replace("2.625", "2.725")), 0.5))
        assertFalse(jsonClose(a, JSONObject(base.replace("412", "412.3")), 0.5))
        assertFalse(jsonClose(a, JSONObject(base.replace("700", "701")), 0.5))
        assertFalse(jsonClose(a, JSONObject(base.replace("\"lineHeight\":20", "\"lineHeight\":20.3")), 0.5))
        assertFalse(jsonClose(a, JSONObject(base.replace("\"x\"", "\"y\"")), 0.5))
        assertFalse(jsonClose(a, JSONObject(base.replace("10.0,20.25", "10.0")), 0.5))
        assertFalse(jsonClose(a, JSONObject(base.replace(",\"n\":null", "")), 0.5))
    }

    private fun jsonClose(a: Any, b: Any, tolerance: Double, tolerant: Boolean = false): Boolean {
        if (a is JSONObject && b is JSONObject) {
            val keys = a.keys().asSequence().toSet()
            if (keys != b.keys().asSequence().toSet()) return false
            return keys.all { jsonClose(a.get(it), b.get(it), tolerance, it == "bounds") }
        }
        if (a is JSONArray && b is JSONArray) {
            if (a.length() != b.length()) return false
            return (0 until a.length()).all { jsonClose(a.get(it), b.get(it), tolerance, tolerant) }
        }
        if (a is Number && b is Number) {
            val gap = Math.abs(a.toDouble() - b.toDouble())
            return if (tolerant) gap <= tolerance else gap == 0.0
        }
        return a == b
    }

    @Test
    fun dialog_bounds_are_in_screen_space() {
        show {
            Text("base", modifier = Modifier.testTag("base"))
            AlertDialog(
                onDismissRequest = {},
                title = { Text("Delete?", modifier = Modifier.testTag("dlg.title")) },
                confirmButton = {
                    Button(onClick = {}, modifier = Modifier.testTag("dlg.ok")) { Text("OK") }
                },
            )
        }
        val title = need(walkSemantics(rule), "dlg.title")
        assertTrue(title.bounds.toString(), title.bounds[0] > 40.0)
        assertTrue(title.bounds.toString(), title.bounds[1] > 200.0 && title.bounds[1] < 700.0)
        assertTrue(title.bounds.toString(), title.bounds[0] + title.bounds[2] < 372.0)
    }

    @Test
    fun dropdown_bounds_are_near_the_anchor() {
        show {
            Box(Modifier.fillMaxSize()) {
                Box(Modifier.align(Alignment.BottomEnd).size(48.dp).testTag("anchor")) {
                    DropdownMenu(expanded = true, onDismissRequest = {}) {
                        DropdownMenuItem(text = { Text("Item A") }, onClick = {}, modifier = Modifier.testTag("itemA"))
                    }
                }
            }
        }
        val tree = walkSemantics(rule)
        val anchor = need(tree, "anchor")
        val item = need(tree, "itemA")
        assertTrue(anchor.bounds.toString(), anchor.bounds[0] > 300.0 && anchor.bounds[1] > 800.0)
        assertTrue(item.bounds.toString(), item.bounds[0] > 100.0)
        assertTrue(item.bounds.toString(), item.bounds[1] > 300.0)
    }

    @Test
    fun wrapper_role_wins_over_child_role() {
        show {
            Box(Modifier.testTag("b").semantics { role = Role.Button }) {
                Text("hi", fontSize = 18.sp)
            }
        }
        val b = need(walkSemantics(rule), "b")
        assertEquals("button", b.role)
        assertEquals("Button", b.nativeType)
        assertEquals("hi", b.text)
        assertEquals(18.0, b.style["fontSize"] as Double, 0.01)
        assertTrue(b.children.isEmpty())
    }

    @Test
    fun roleless_wrapper_takes_child_role() {
        show {
            Box(Modifier.size(40.dp).testTag("w")) {
                Box(Modifier.fillMaxSize().semantics { role = Role.Switch })
            }
        }
        val w = need(walkSemantics(rule), "w")
        assertEquals("switch", w.role)
        assertEquals("Switch", w.nativeType)
        assertTrue(w.children.isEmpty())
    }

    @Test
    fun framework_version_has_both_parts() {
        val version = frameworkVersion()
        assertTrue(version, Regex("^compose-ui \\d+\\.\\d+\\.\\d+\\S*; robolectric \\d+\\.\\d+\\.\\d+\\S*$").matches(version))
    }

    private fun sampleTree(): JSONObject {
        show {
            Column(Modifier.padding(24.dp)) {
                Text("Sign in", fontSize = 24.sp, fontWeight = FontWeight.Bold, color = Color(0xFF111827), modifier = Modifier.testTag("title"))
                Button(onClick = {}, modifier = Modifier.testTag("submit").fillMaxWidth().height(48.dp)) {
                    Text("Go", fontSize = 14.sp, fontWeight = FontWeight.Medium, color = Color.White)
                }
                Image(ImageBitmap(20, 20), contentDescription = "logo", modifier = Modifier.size(20.dp))
            }
        }
        return buildCapture(
            screen = "login",
            state = "default",
            device = device,
            elements = walkSemantics(rule),
            frameworkVersion = "compose-ui 1.12.1; robolectric 4.18.1",
        )
    }

    private fun schema(): JSONObject =
        JSONObject(File("src/test/resources/capture.schema.json").readText(Charsets.UTF_8))

    private fun resolve(schema: JSONObject, node: JSONObject): JSONObject {
        val ref = node.optString("\$ref")
        if (ref.isEmpty()) return node
        return schema.getJSONObject("\$defs").getJSONObject(ref.substringAfterLast('/'))
    }

    private fun typeMatches(types: List<String>, value: Any): Boolean = types.any { type ->
        when (type) {
            "null" -> value === JSONObject.NULL
            "string" -> value is String
            "boolean" -> value is Boolean
            "integer" -> value is Int || value is Long
            "number" -> value is Number
            "array" -> value is JSONArray
            "object" -> value is JSONObject
            else -> false
        }
    }

    private fun violations(root: JSONObject, node: JSONObject, value: Any, path: String, out: MutableList<String>) {
        val rawNode = node
        val resolved = resolve(root, rawNode)
        val any = resolved.optJSONArray("anyOf")
        if (any != null) {
            if (value === JSONObject.NULL) return
            for (i in 0 until any.length()) {
                val branch = any.getJSONObject(i)
                val local = mutableListOf<String>()
                violations(root, branch, value, path, local)
                if (local.isEmpty()) return
            }
            out.add("$path matches no anyOf branch")
            return
        }
        val typeValue = resolved.opt("type")
        if (typeValue != null) {
            val types = if (typeValue is JSONArray) List(typeValue.length()) { typeValue.getString(it) } else listOf(typeValue as String)
            if (!typeMatches(types, value)) {
                out.add("$path has type ${value.javaClass.simpleName}, wanted $types")
                return
            }
        }
        val enum = resolved.optJSONArray("enum")
        if (enum != null) {
            val allowed = List(enum.length()) { enum.get(it) }
            if (value !in allowed) out.add("$path=$value not in $allowed")
        }
        val pattern = resolved.optString("pattern")
        if (pattern.isNotEmpty() && value is String && !Regex(pattern).matches(value)) {
            out.add("$path=$value does not match $pattern")
        }
        if (value is JSONObject) {
            val properties = resolved.optJSONObject("properties") ?: JSONObject()
            val required = resolved.optJSONArray("required")
            if (required != null) {
                for (i in 0 until required.length()) {
                    if (!value.has(required.getString(i))) out.add("$path missing ${required.getString(i)}")
                }
            }
            for (key in value.keys()) {
                val sub = properties.optJSONObject(key)
                if (sub == null) {
                    out.add("$path has unknown key $key")
                } else {
                    violations(root, sub, value.get(key), "$path.$key", out)
                }
            }
        }
        if (value is JSONArray) {
            val items = resolved.optJSONObject("items")
            val min = resolved.optInt("minItems", 0)
            val max = resolved.optInt("maxItems", Int.MAX_VALUE)
            if (value.length() < min || value.length() > max) out.add("$path length ${value.length()} outside $min..$max")
            if (items != null) {
                for (i in 0 until value.length()) violations(root, items, value.get(i), "$path[$i]", out)
            }
        }
    }

    @Test
    fun json_keys_match_contract() {
        val capture = sampleTree()
        val root = schema()
        val found = mutableListOf<String>()
        violations(root, root, capture, "capture", found)
        assertTrue(found.toString(), found.isEmpty())
        assertEquals("protodactyl.capture/1", capture.getString("schema"))
        assertEquals("compose-host", capture.getString("source"))
        assertEquals("excluded", capture.getString("systemUi"))
        assertEquals("protodactyl-compose", capture.getJSONObject("adapter").getString("name"))
    }

    @Test
    fun schema_validator_rejects_bad_documents() {
        val root = schema()
        val good = sampleTree()

        val missing = JSONObject(good.toString())
        missing.remove("elements")
        val a = mutableListOf<String>()
        violations(root, root, missing, "c", a)
        assertFalse(a.isEmpty())

        val wrongType = JSONObject(good.toString())
        wrongType.put("screen", 3)
        val b = mutableListOf<String>()
        violations(root, root, wrongType, "c", b)
        assertFalse(b.isEmpty())

        val extra = JSONObject(good.toString())
        extra.getJSONArray("elements").getJSONObject(0).put("invented", 1)
        val c = mutableListOf<String>()
        violations(root, root, extra, "c", c)
        assertFalse(c.isEmpty())
    }

    @Test
    fun json_null_id_and_text_are_present() {
        val capture = sampleTree()
        val flat = ArrayList<JSONObject>()
        fun collect(array: JSONArray) {
            for (i in 0 until array.length()) {
                flat.add(array.getJSONObject(i))
                collect(array.getJSONObject(i).getJSONArray("children"))
            }
        }
        collect(capture.getJSONArray("elements"))
        val untagged = flat.first { it.getString("role") == "image" }
        assertTrue(untagged.has("id"))
        assertTrue(untagged.isNull("id"))
        assertTrue(untagged.has("text"))
        assertTrue(untagged.isNull("text"))
        val title = flat.first { it.opt("id") == "title" }
        assertEquals(700, title.getJSONObject("style").get("fontWeight"))
        assertTrue(title.getJSONObject("style").get("fontWeight") is Int)
        assertEquals(4, title.getJSONArray("bounds").length())
        assertFalse(title.has("visible"))
    }

    @Test
    fun json_keys_are_sorted_and_numbers_clean() {
        val capture = sampleTree()
        val text = encodeCapture(capture)
        fun sortedKeys(obj: JSONObject) {
            val keys = obj.keys().asSequence().toList()
            assertEquals(keys.sorted(), keys)
            for (key in keys) {
                val value = obj.get(key)
                if (value is JSONObject) sortedKeys(value)
                if (value is JSONArray) {
                    for (i in 0 until value.length()) {
                        val item = value.get(i)
                        if (item is JSONObject) sortedKeys(item)
                    }
                }
            }
        }
        sortedKeys(JSONObject(text))
        assertTrue(text.endsWith("\n"))
        assertFalse(Regex("\\d\\.0[,\\s\\]]").containsMatchIn(text))
        assertFalse(text.contains("\\/"))
    }

    @Test
    fun cleaned_numbers_round_to_three_places() {
        assertEquals(24L, cleanNumber(24.0))
        assertEquals(169.75, cleanNumber(169.7500001))
        assertEquals(0.333, cleanNumber(1.0 / 3.0))
    }

    @Test
    fun sample_capture_matches_committed() {
        val text = encodeCapture(sampleTree())
        val file = File("src/test/resources/sample.capture.json")
        if (System.getenv("PROTODACTYL_UPDATE_SAMPLE") != null) {
            file.writeText(text, Charsets.UTF_8)
        }
        assertTrue(jsonClose(JSONObject(file.readText(Charsets.UTF_8)), JSONObject(text), 0.5))
    }

    @Test
    fun bottom_gravity_dialog_sits_at_the_bottom() {
        show {
            Dialog(onDismissRequest = {}, properties = DialogProperties(usePlatformDefaultWidth = false)) {
                (LocalView.current.parent as DialogWindowProvider).window.setGravity(Gravity.BOTTOM)
                Box(Modifier.size(300.dp, 100.dp).testTag("sheet"))
            }
        }
        val sheet = need(walkSemantics(rule), "sheet")
        assertTrue(sheet.bounds.toString(), sheet.bounds[1] > 780.0)
        assertTrue(sheet.bounds.toString(), sheet.bounds[1] + sheet.bounds[3] <= 916.0)
    }

    @Test
    fun top_start_popup_is_not_centred() {
        show {
            Popup(alignment = Alignment.TopStart, offset = IntOffset(50, 60)) {
                Box(Modifier.size(100.dp, 50.dp).testTag("pop"))
            }
        }
        val pop = need(walkSemantics(rule), "pop")
        assertTrue(pop.bounds.toString(), pop.bounds[0] < 40.0 && pop.bounds[1] < 40.0)
    }
}
