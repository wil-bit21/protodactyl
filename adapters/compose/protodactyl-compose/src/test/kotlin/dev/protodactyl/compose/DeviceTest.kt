package dev.protodactyl.compose

import org.junit.Assert.assertEquals
import org.junit.Test

class DeviceTest {
    @Test
    fun qualifiers_for_pixel_8() {
        val device = ProtodactylDevice("pixel-8", 412.0, 915.0, 2.625, "android")
        assertEquals("w412dp-h915dp-420dpi", device.qualifiers())
    }

    @Test
    fun qualifiers_round_density_to_dpi() {
        val device = ProtodactylDevice("acme-tablet", 400.0, 640.0, 2.0, "android")
        assertEquals("w400dp-h640dp-320dpi", device.qualifiers())
        val odd = ProtodactylDevice("odd", 360.0, 800.0, 2.2, "android")
        assertEquals("w360dp-h800dp-352dpi", odd.qualifiers())
    }

    @Test
    fun pixel_size_is_rounded_logical_size_times_density() {
        val device = ProtodactylDevice("pixel-8", 412.0, 915.0, 2.625, "android")
        assertEquals(1082, device.pixelWidth())
        assertEquals(2402, device.pixelHeight())
        val tablet = ProtodactylDevice("acme-tablet", 400.0, 640.0, 2.0, "android")
        assertEquals(800, tablet.pixelWidth())
        assertEquals(1280, tablet.pixelHeight())
    }
}
