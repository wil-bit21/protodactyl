package dev.protodactyl.compose

import android.content.res.Resources
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontListFontFamily
import androidx.compose.ui.text.font.ResourceFont

private val weightWords = setOf(
    "thin", "extralight", "ultralight", "light", "regular", "normal", "book", "medium",
    "semibold", "demibold", "bold", "extrabold", "ultrabold", "heavy", "black",
    "italic", "oblique", "extra", "ultra", "semi", "demi",
    "100", "200", "300", "400", "500", "600", "700", "800", "900",
)

fun normalizeFamily(name: String): String = name.trim().lowercase().replace('-', '_').replace(' ', '_')

fun matchDeclaredFamily(entry: String, families: List<String>): String? {
    val name = normalizeFamily(entry)
    return families
        .filter { family ->
            val normal = normalizeFamily(family)
            normal.isNotEmpty() && (name == normal || name.startsWith(normal + "_"))
        }
        .maxByOrNull { it.length }
}

fun familyForResourceName(entry: String, families: List<String>): String {
    matchDeclaredFamily(entry, families)?.let { return it }
    val tokens = normalizeFamily(entry).split('_').filter { it.isNotEmpty() }.toMutableList()
    while (tokens.size > 1 && tokens.last() in weightWords) tokens.removeAt(tokens.size - 1)
    return tokens.joinToString(" ") { token -> token.replaceFirstChar { it.uppercase() } }
}

fun resourceFontNamer(resources: Resources, families: List<String>): FontFamilyNamer = { family ->
    genericFamilyName(family) ?: resourceEntryNames(resources, family).let { names ->
        names.firstNotNullOfOrNull { matchDeclaredFamily(it, families) }
            ?: names.firstOrNull()?.let { familyForResourceName(it, families) }
    }
}

private fun resourceEntryNames(resources: Resources, family: FontFamily): List<String> {
    val fonts = (family as? FontListFontFamily) ?: return emptyList()
    return fonts.mapNotNull { font ->
        val resource = font as? ResourceFont ?: return@mapNotNull null
        runCatching { resources.getResourceEntryName(resource.resId) }.getOrNull()
    }
}

data class UnappliedFont(val text: String, val family: String)

class FontReport(val unapplied: List<UnappliedFont>, val applied: Set<String>)

private val systemFamilyNames = setOf("roboto", "sans_serif")

fun findUnappliedFonts(
    roots: List<SemanticsNode>,
    namer: FontFamilyNamer = ::genericFamilyName,
    declared: List<String> = emptyList(),
): FontReport {
    val unapplied = ArrayList<UnappliedFont>()
    val applied = LinkedHashSet<String>()
    val system = declared.firstOrNull { normalizeFamily(it) in systemFamilyNames }
    for (root in roots) collectUnapplied(root, false, namer, system, unapplied, applied)
    return FontReport(unapplied, applied)
}

private fun collectUnapplied(
    node: SemanticsNode,
    hidden: Boolean,
    namer: FontFamilyNamer,
    system: String?,
    out: MutableList<UnappliedFont>,
    applied: MutableSet<String>,
) {
    val config = node.config
    val hiddenHere = hidden || config.contains(SemanticsProperties.InvisibleToUser) ||
        config.contains(SemanticsProperties.HideFromAccessibility)
    val editable = config.getOrNull(SemanticsProperties.EditableText)?.text
    val plain = config.getOrNull(SemanticsProperties.Text)?.joinToString("\n") { it.text }
    val text = editable ?: plain
    if (!hiddenHere && !text.isNullOrBlank()) {
        val style = effectiveTextStyle(node)
        if (style != null) {
            val family = style.fontFamily
            if (family == null) {
                out.add(UnappliedFont(text, "none"))
            } else if (family == FontFamily.Default || family == FontFamily.SansSerif) {
                if (system != null) {
                    applied.add(normalizeFamily(system))
                } else {
                    out.add(UnappliedFont(text, if (family == FontFamily.Default) "Default" else "SansSerif"))
                }
            } else {
                namer(family)?.let { applied.add(normalizeFamily(it)) }
            }
        }
    }
    node.children.forEach { collectUnapplied(it, hiddenHere, namer, system, out, applied) }
}

fun firstWords(text: String): String {
    val words = text.trim().split(Regex("\\s+")).take(6).joinToString(" ")
    return if (words.length > 48) words.substring(0, 48) else words
}
