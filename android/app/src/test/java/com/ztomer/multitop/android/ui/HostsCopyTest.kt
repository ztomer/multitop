package com.ztomer.multitop.android.ui

import com.ztomer.multitop.android.api.HealthSummary
import com.ztomer.multitop.android.api.HostRow
import com.ztomer.multitop.android.api.Over
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

/** The panel's states are told apart by glyph and words, never by colour alone (house UI rule 5). */
class HostsCopyTest {
    private fun row(
        reading: Boolean,
        breaching: Boolean,
        reachable: Boolean,
        over: List<Over>? = if (breaching) listOf(disk) else emptyList(),
    ) = HostRow("db-02", null, 22, reading, if (reading) 50 else null, breaching, reachable, over)

    private fun over(vararg over: Over): String {
        val row = row(reading = true, breaching = over.isNotEmpty(), reachable = true, over = over.toList())
        return HostsCopy.row(row)
    }

    @Test
    fun `every row state has its own glyph`() {
        val glyphs =
            listOf(
                row(reading = true, breaching = false, reachable = true),
                row(reading = true, breaching = true, reachable = true),
                row(reading = false, breaching = false, reachable = true),
                row(reading = false, breaching = false, reachable = false),
            ).map { HostsCopy.row(it).substringBefore(' ') }
        assertEquals(listOf("✓", "⚠", "·", "✗"), glyphs)
    }

    @Test
    fun `an unread host is never summed as well`() {
        assertEquals("· 0 healthy, 1 not read yet of 1 host", HostsCopy.summary(HealthSummary(1, 0, 0, 1, 0)))
        assertEquals("✓ 2 healthy of 2 hosts", HostsCopy.summary(HealthSummary(2, 2, 0, 0, 0)))
        assertEquals(HostsCopy.NO_HOSTS, HostsCopy.summary(HealthSummary(0, 0, 0, 0, 0)))
    }

    @Test
    fun `what is over is named, two at most, and the rest are counted`() {
        assertEquals("⚠ db-02: disk (/srv) 94%", over(disk))
        assertEquals("⚠ db-02: processor 97%, disk (/srv) 94%", over(processor, disk))
        assertEquals("⚠ db-02: processor 97%, disk (/srv) 94% and 1 more", over(processor, disk, memory))
        assertEquals("✓ db-02: health 50/100", over())
    }

    @Test
    fun `a host that cannot be reached is not said to be over`() {
        assertEquals("✗ db-02: unreachable", HostsCopy.row(row(reading = true, breaching = true, reachable = false)))
    }

    @Test
    fun `a server too old to say what is over is worded as before`() {
        val old = row(reading = true, breaching = true, reachable = true, over = null)
        assertEquals("⚠ db-02: breaching, health 50/100", HostsCopy.row(old))
        assertEquals("✓ db-02: health 50/100", HostsCopy.row(old.copy(breaching = false)))
        assertEquals("· 1 healthy, 1 not read yet of 2 hosts", HostsCopy.summary(HealthSummary(2, 1, 0, 1, null)))
    }

    @Test
    fun `the sum tells a lost host from one not read yet`() {
        assertEquals("⚠ 2 healthy, 1 unreachable of 3 hosts", HostsCopy.summary(HealthSummary(3, 2, 0, 1, 1)))
        assertEquals(
            "⚠ 1 healthy, 1 over a limit, 1 unreachable, 2 not read yet of 5 hosts",
            HostsCopy.summary(HealthSummary(5, 1, 1, 3, 1)),
        )
    }

    private companion object {
        val processor = Over("processor", null, 96.5)
        val disk = Over("disk", "/srv", 94.0)
        val memory = Over("memory", null, 88.2)
    }
}
