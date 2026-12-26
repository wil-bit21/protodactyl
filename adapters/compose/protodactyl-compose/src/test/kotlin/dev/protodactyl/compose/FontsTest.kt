package dev.protodactyl.compose

import org.junit.Assert.assertEquals
import org.junit.Test

class FontsTest {
    private val families = listOf("Inter", "Roboto Slab")

    @Test
    fun prefix_with_separator_matches() {
        assertEquals("Inter", familyForResourceName("inter_18pt_regular", families))
        assertEquals("Inter", familyForResourceName("inter_variable", families))
        assertEquals("Inter", familyForResourceName("inter", families))
        assertEquals("Roboto Slab", familyForResourceName("roboto_slab_bold", families))
    }

    @Test
    fun longer_name_does_not_match_a_prefix_family() {
        assertEquals("Interstate", familyForResourceName("interstate_regular", families))
    }
}
