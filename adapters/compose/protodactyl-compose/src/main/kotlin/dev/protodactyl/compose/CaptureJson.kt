package dev.protodactyl.compose

import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import kotlin.math.round
import org.json.JSONArray
import org.json.JSONObject

const val CAPTURE_SCHEMA = "protodactyl.capture/1"
const val CAPTURE_SOURCE = "compose-host"
const val ADAPTER_NAME = "protodactyl-compose"

fun cleanNumber(value: Double): Any {
    val rounded = round(value * 1000.0) / 1000.0
    return if (rounded == Math.floor(rounded) && Math.abs(rounded) < 1e15) rounded.toLong() else rounded
}

fun frameworkVersion(): String {
    val loader = Thread.currentThread().contextClassLoader ?: CaptureElement::class.java.classLoader
    val ui = loader?.getResourceAsStream("META-INF/androidx.compose.ui_ui.version")
        ?.use { it.readBytes().toString(Charsets.UTF_8).trim() }
        ?.ifEmpty { null } ?: "unknown"
    return "compose-ui $ui; robolectric ${BuildConfig.ROBOLECTRIC_VERSION}"
}

private fun sorted(map: Map<String, Any?>): JSONObject {
    val out = JSONObject()
    for (key in map.keys.sorted()) out.put(key, json(map[key]))
    return out
}

private fun json(value: Any?): Any = when (value) {
    null -> JSONObject.NULL
    is Map<*, *> -> sorted(value.entries.associate { it.key as String to it.value })
    is List<*> -> JSONArray().also { array -> value.forEach { array.put(json(it)) } }
    is Double -> cleanNumber(value)
    is Float -> cleanNumber(value.toDouble())
    else -> value
}

private fun elementJson(element: CaptureElement): Map<String, Any?> {
    val map = LinkedHashMap<String, Any?>()
    map["id"] = element.id
    map["nativeType"] = element.nativeType
    map["role"] = element.role
    map["bounds"] = element.bounds
    map["text"] = element.text
    map["style"] = element.style.filterValues { it != null }
    map["styleSource"] = element.styleSource
    if (!element.visible) map["visible"] = false
    if (element.window > 0) map["window"] = element.window
    map["children"] = element.children.map { elementJson(it) }
    return map
}

fun buildCapture(
    screen: String,
    state: String,
    device: ProtodactylDevice,
    elements: List<CaptureElement>,
    image: String? = "screen.png",
    frameworkVersion: String? = frameworkVersion(),
    adapterVersion: String = BuildConfig.ADAPTER_VERSION,
): JSONObject {
    val map = LinkedHashMap<String, Any?>()
    map["schema"] = CAPTURE_SCHEMA
    map["source"] = CAPTURE_SOURCE
    val adapter = LinkedHashMap<String, Any?>()
    adapter["name"] = ADAPTER_NAME
    adapter["version"] = adapterVersion
    if (frameworkVersion != null) adapter["frameworkVersion"] = frameworkVersion
    map["adapter"] = adapter
    map["screen"] = screen
    map["state"] = state
    map["device"] = device.id
    map["viewport"] = mapOf(
        "width" to device.width,
        "height" to device.height,
        "density" to device.density,
    )
    if (image != null) map["image"] = image
    map["systemUi"] = "excluded"
    map["elements"] = elements.map { elementJson(it) }
    return sorted(map)
}

fun encodeCapture(capture: JSONObject): String = capture.toString(2).replace("\\/", "/") + "\n"

fun writeBytesAtomic(target: File, bytes: ByteArray) {
    target.absoluteFile.parentFile?.mkdirs()
    val temp = File(target.path + ".tmp")
    try {
        temp.writeBytes(bytes)
        Files.move(temp.toPath(), target.toPath(), StandardCopyOption.REPLACE_EXISTING)
    } catch (error: Throwable) {
        temp.delete()
        throw error
    }
}

fun writeCapture(target: File, capture: JSONObject) {
    writeBytesAtomic(target, encodeCapture(capture).toByteArray(Charsets.UTF_8))
}
