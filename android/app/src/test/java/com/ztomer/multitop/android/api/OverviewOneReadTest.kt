package com.ztomer.multitop.android.api

import com.ztomer.multitop.android.pairing.Fixtures
import com.ztomer.multitop.android.pairing.Pairing
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.fail

/**
 * MON.OVERVIEWONEREAD: the screen's count and its rows come from one snapshot.
 * The stand-in server answers every endpoint from its state at the moment it
 * is asked, and a reading of its one host lands right after the first request
 * of a read -- the race that made the panel say "1 unread" over a read row.
 */
class OverviewOneReadTest {
    private class RacingServer : ServerApi.Transport {
        var read = false
        val asked = mutableListOf<String>()

        override fun exchange(path: String): Pair<Int, String> {
            val health =
                """{"total":1,"healthy":${if (read) 1 else 0},"breaching":0,"unread":${if (read) 0 else 1}}"""
            val hosts =
                """[{"host":"h","name":null,"port":22,"user":"","has_snapshot":$read,""" +
                    """"health":${if (read) 90 else null},"breaching":false,"reachable":true}]"""
            val body =
                when (path) {
                    "/api/health" -> health
                    "/api/hosts" -> hosts
                    "/api/overview" -> """{"health":$health,"hosts":$hosts}"""
                    else -> return 404 to """{"error":"not found"}"""
                }
            asked += path
            read = true // the reading lands between this request and the next
            return 200 to body
        }
    }

    @Test
    fun `a reading landing mid-read never splits the count from the rows`() {
        val server = RacingServer()
        val pairing = Pairing("192.0.2.1", 8091, "0".repeat(64), Fixtures.certificate("server"))
        val fetched = ServerApi(pairing, { true }, 1, server).overview()
        val o = (fetched as? Fetch.Read ?: fail("expected a read, got $fetched")).overview
        assertEquals(o.hosts.count { !it.hasReading }, o.health.unread, "health ${o.health} against rows ${o.hosts}")
        assertEquals(o.hosts.size, o.health.total)
        assertEquals(listOf("/api/overview"), server.asked)
    }
}
