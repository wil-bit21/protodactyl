package dev.protodactyl.compose

import android.graphics.Rect
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.GenericFontFamily
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.TextUnit

data class CaptureElement(
    val id: String?,
    val nativeType: String,
    val role: String,
    val bounds: List<Double>,
    val text: String?,
    val style: Map<String, Any?>,
    val styleSource: String,
    val visible: Boolean,
    val children: List<CaptureElement>,
    val window: Int = 0,
)

typealias FontFamilyNamer = (FontFamily) -> String?

fun genericFamilyName(family: FontFamily): String? = (family as? GenericFontFamily)?.name

internal class RootPlacement(
    val node: SemanticsNode,
    val view: View,
    val origin: Offset,
    val frame: Offset,
)

internal fun semanticsRoots(rule: ComposeContentTestRule): List<SemanticsNode> =
    rule.onAllNodes(isRoot(), useUnmergedTree = true).fetchSemanticsNodes()

private fun intPair(view: View, window: Boolean): IntArray {
    val out = IntArray(2)
    if (window) view.getLocationInWindow(out) else view.getLocationOnScreen(out)
    return out
}

internal fun rootPlacements(rule: ComposeContentTestRule): List<RootPlacement> {
    val roots = semanticsRoots(rule)
    val base = roots.firstOrNull() ?: return emptyList()
    val baseView = base.root as View
    val baseScreen = base.positionOnScreen
    val baseWindowScreen = intPair(baseView, false).let { s ->
        intPair(baseView, true).let { w -> Offset((s[0] - w[0]).toFloat(), (s[1] - w[1]).toFloat()) }
    }
    val container = Rect(
        baseWindowScreen.x.toInt(),
        baseWindowScreen.y.toInt(),
        baseWindowScreen.x.toInt() + baseView.rootView.width,
        baseWindowScreen.y.toInt() + baseView.rootView.height,
    )
    val out = ArrayList<RootPlacement>()
    for ((index, root) in roots.withIndex()) {
        val view = root.root as View
        if (index == 0) {
            out.add(RootPlacement(root, view, baseScreen, Offset.Zero))
            continue
        }
        val screen = intPair(view, false)
        val local = intPair(view, true)
        val reported = Offset((screen[0] - local[0]).toFloat(), (screen[1] - local[1]).toFloat())
        val decor = view.rootView
        val params = decor.layoutParams as? WindowManager.LayoutParams
        var frame = reported
        if (params != null && decor.width > 0 && decor.height > 0) {
            val placed = Rect()
            Gravity.apply(params.gravity, decor.width, decor.height, container, params.x, params.y, placed)
            frame = Offset(placed.left.toFloat(), placed.top.toFloat())
        }
        out.add(RootPlacement(root, view, baseScreen - (frame - reported), frame - baseScreen))
    }
    return out
}

fun walkSemantics(
    rule: ComposeContentTestRule,
    familyName: FontFamilyNamer = ::genericFamilyName,
): List<CaptureElement> {
    val out = ArrayList<CaptureElement>()
    for ((window, placement) in rootPlacements(rule).withIndex()) {
        val root = placement.node
        val found = ArrayList<CaptureElement>()
        visit(root, root.layoutInfo.density, familyName, false, placement.origin, found)
        found.mapTo(out) { it.copy(window = window) }
    }
    return out
}

private fun visit(
    node: SemanticsNode,
    density: Density,
    familyName: FontFamilyNamer,
    hidden: Boolean,
    origin: Offset,
    into: MutableList<CaptureElement>,
) {
    val config = node.config
    val tag = config.getOrNull(SemanticsProperties.TestTag)
    val texts = config.getOrNull(SemanticsProperties.Text)
    val editable = config.getOrNull(SemanticsProperties.EditableText)
    val description = config.getOrNull(SemanticsProperties.ContentDescription)
    val role = config.getOrNull(SemanticsProperties.Role)
    val collection = config.getOrNull(SemanticsProperties.CollectionInfo)
    val hiddenHere = hidden || config.contains(SemanticsProperties.InvisibleToUser) ||
        config.contains(SemanticsProperties.HideFromAccessibility)
    val kept = tag != null || texts != null || editable != null || description != null ||
        role != null || collection != null
    if (!kept || node.boundsInRoot.isEmpty) {
        node.children.forEach { visit(it, density, familyName, hiddenHere, origin, into) }
        return
    }
    val roleName = roleName(node, role)
    val text = editable?.text ?: texts?.joinToString("\n") { it.text }
    val style = if (texts != null && editable == null) textStyle(node, density, familyName) else emptyMap()
    val children = ArrayList<CaptureElement>()
    node.children.forEach { visit(it, density, familyName, hiddenHere, origin, children) }
    val d = density.density.toDouble()
    val position = node.positionOnScreen - origin
    val element = CaptureElement(
        id = tag,
        nativeType = nativeType(collection != null, role, editable != null, texts != null),
        role = roleName,
        bounds = listOf(
            position.x / d,
            position.y / d,
            node.size.width / d,
            node.size.height / d,
        ),
        text = text,
        style = style,
        styleSource = if (style.isEmpty()) "none" else "exact",
        visible = !hiddenHere,
        children = children,
    )
    into.add(absorbSameBoundsChild(element))
}

private fun absorbSameBoundsChild(wrapper: CaptureElement): CaptureElement {
    if (wrapper.id == null || wrapper.children.size != 1) return wrapper
    val child = wrapper.children[0]
    if (child.id != null) return wrapper
    val same = wrapper.bounds.indices.all { Math.abs(wrapper.bounds[it] - child.bounds[it]) <= 1.0 }
    if (!same) return wrapper
    return wrapper.copy(
        nativeType = if (wrapper.role != "none") wrapper.nativeType else child.nativeType,
        role = if (wrapper.role != "none") wrapper.role else child.role,
        text = child.text ?: wrapper.text,
        style = child.style.ifEmpty { wrapper.style },
        styleSource = if (child.style.isNotEmpty()) child.styleSource else wrapper.styleSource,
        visible = wrapper.visible && child.visible,
        children = child.children,
    )
}

private fun roleName(node: SemanticsNode, role: Role?): String {
    when (role) {
        Role.Button -> return "button"
        Role.Switch -> return "switch"
        Role.Checkbox -> return "checkbox"
        Role.Tab -> return "tab"
        Role.Image -> return "image"
        Role.RadioButton -> return "radio"
    }
    if (node.config.contains(SemanticsProperties.EditableText)) return "textfield"
    if (node.config.contains(SemanticsProperties.Heading)) return "heading"
    return "none"
}

private fun nativeType(collection: Boolean, role: Role?, editable: Boolean, text: Boolean): String {
    if (collection) return "LazyList"
    if (editable) return "TextField"
    if (role != null) {
        return when (role) {
            Role.Button -> "Button"
            Role.Switch -> "Switch"
            Role.Checkbox -> "Checkbox"
            Role.Tab -> "Tab"
            Role.Image -> "Image"
            Role.RadioButton -> "RadioButton"
            Role.DropdownList -> "DropdownList"
            else -> "Semantics"
        }
    }
    return if (text) "Text" else "Semantics"
}

private fun textStyle(
    node: SemanticsNode,
    density: Density,
    familyName: FontFamilyNamer,
): Map<String, Any?> {
    val style = effectiveTextStyle(node) ?: return emptyMap()
    val out = LinkedHashMap<String, Any?>()
    spToDp(style.fontSize, density)?.let { out["fontSize"] = it }
    style.fontWeight?.let { out["fontWeight"] = it.weight }
    if (style.color != Color.Unspecified) out["color"] = hexColor(style.color.toArgb())
    style.fontFamily?.let { family -> familyName(family)?.let { out["fontFamily"] = it } }
    spToDp(style.lineHeight, density)?.let { out["lineHeight"] = it }
    return out
}

internal fun effectiveTextStyle(node: SemanticsNode): TextStyle? {
    val layouts = ArrayList<TextLayoutResult>()
    node.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action?.invoke(layouts)
    val layout = layouts.firstOrNull() ?: return null
    val input = layout.layoutInput
    var style = input.style
    val whole = input.text.spanStyles.firstOrNull { it.start == 0 && it.end == input.text.length }
    if (whole != null) style = style.merge(whole.item)
    return style
}

private fun spToDp(unit: TextUnit, density: Density): Double? {
    if (!unit.isSp) return null
    return with(density) { unit.toDp().value.toDouble() }
}

fun hexColor(argb: Int): String {
    val alpha = (argb ushr 24) and 0xFF
    val rgb = "#%02X%02X%02X".format((argb shr 16) and 0xFF, (argb shr 8) and 0xFF, argb and 0xFF)
    return if (alpha == 255) rgb else rgb + "%02X".format(alpha)
}
