package dev.protodactyl.compose

import kotlin.math.roundToInt

data class ProtodactylDevice(
    val id: String,
    val width: Double,
    val height: Double,
    val density: Double,
    val platform: String,
) {
    fun qualifiers(): String =
        "w${width.roundToInt()}dp-h${height.roundToInt()}dp-${(density * 160).roundToInt()}dpi"

    fun pixelWidth(): Int = (width * density).roundToInt()

    fun pixelHeight(): Int = (height * density).roundToInt()
}
