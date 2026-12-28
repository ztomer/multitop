package com.ztomer.multitop.android.api

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.assertThrows

/** The endpoints' bodies, in the exact shape `crates/multitop/src/server/hosts.rs` writes them. */
class OverviewJsonTest {
    @Test
    fun `health is the server's own count`() {
        assertEquals(
            HealthSummary(total = 3, healthy = 1, breaching = 1, unread = 1, unreachable = 1),
            OverviewJson.health("""{"breaching":1,"healthy":1,"total":3,"unread":1,"unreachable":1}"""),
        )
    }

    @Test
    fun `a host row reads every field, and an unread host has no health`() {
        val rows =
            OverviewJson.hosts(
                """[{"breaching":false,"has_snapshot":true,"health":87,"host":"198.51.100.5","name":"gallery",""" +
                    """"over":[],"port":22,"reachable":true,"user":""},""" +
                    """{"breaching":false,"has_snapshot":false,"health":null,"host":"nas","name":null,""" +
                    """"over":[],"port":2222,"reachable":false,"user":"root"}]""",
            )
        assertEquals(HostRow("198.51.100.5", "gallery", 22, true, 87, false, true, emptyList()), rows[0])
        assertEquals("gallery", rows[0].label)
        assertNull(rows[1].health)
        assertEquals("nas", rows[1].label)
    }

    private fun overOf(over: String): List<Over>? =
        OverviewJson
            .hosts(
                """[{"breaching":true,"has_snapshot":true,"health":70,"host":"db-02","name":null,$over""" +
                    """"port":22,"reachable":true,"user":"ops"}]""",
            ).single()
            .over

    @Test
    fun `what is over is read in the server's order, a disk with its mount`() {
        assertEquals(
            listOf(Over("disk", "/", 98.5), Over("processor", null, 84.0)),
            overOf(
                """"over":[{"limit":90,"mount":"/","pct":98.5,"what":"disk"},""" +
                    """{"limit":80,"mount":null,"pct":84,"what":"processor"}],""",
            ),
        )
    }

    @Test
    fun `a server too old to say what is over or lost is read, and one that says it wrongly is not`() {
        assertNull(overOf(""))
        assertNull(OverviewJson.health("""{"breaching":0,"healthy":1,"total":1,"unread":0}""").unreachable)
        for ((over, field) in listOf(
            """"over":null,""" to "over",
            """"over":[{"mount":null,"what":"memory"}],""" to "pct",
            """"over":[{"mount":null,"what":"memory","pct":"91"}],""" to "pct",
        )) {
            val e = assertThrows<OverviewJson.Malformed> { overOf(over) }
            assertTrue(field in e.message.orEmpty(), e.message)
        }
    }

    @Test
    fun `a missing field is refused by name, never defaulted`() {
        // The server before A2.5 sent no `unread`; a reader that defaulted it to
        // 0 would show every unread host as healthy again.
        val e = assertThrows<OverviewJson.Malformed> { OverviewJson.health("""{"breaching":0,"healthy":1,"total":1}""") }
        assertTrue("unread" in e.message.orEmpty(), e.message)
        val wrong = assertThrows<OverviewJson.Malformed> { OverviewJson.hosts("""[{"host":1}]""") }
        assertTrue("host" in wrong.message.orEmpty(), wrong.message)
        assertThrows<OverviewJson.Malformed> { OverviewJson.hosts("not json") }
    }

    @Test
    fun `the overview is both bodies in one, and a wrong-typed half is refused by name`() {
        val o =
            OverviewJson.overview(
                """{"health":{"breaching":0,"healthy":0,"total":1,"unread":1},""" +
                    """"hosts":[{"breaching":false,"has_snapshot":false,"health":null,"host":"nas","name":null,""" +
                    """"port":22,"reachable":true,"user":""}]}""",
            )
        assertEquals(HealthSummary(total = 1, healthy = 0, breaching = 0, unread = 1, unreachable = null), o.health)
        assertEquals("nas", o.hosts.single().host)
        for ((body, field) in listOf(
            """{"health":[],"hosts":[]}""" to "health",
            """{"health":{},"hosts":{}}""" to "total",
            """{"health":{"breaching":0,"healthy":0,"total":0,"unread":0},"hosts":{}}""" to "hosts",
        )) {
            val e = assertThrows<OverviewJson.Malformed> { OverviewJson.overview(body) }
            assertTrue(field in e.message.orEmpty(), e.message)
        }
    }
}
