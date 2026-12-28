package com.ztomer.multitop.android.api

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** One figure that is past its alert limit now: a host's processor, its memory or one of its disks. */
data class Over(
    /** What it is, in the server's own word. */
    val what: String,
    /** Where a disk is mounted; null for what has no mount. */
    val mount: String?,
    val percent: Double,
)

/** One row of `/api/hosts`: what the server knows about one host it watches. */
data class HostRow(
    val host: String,
    /** The config's `name = "..."`, when the host has one. */
    val name: String?,
    val port: Int,
    /** Whether the server has read this host at all. */
    val hasReading: Boolean,
    /** 0-100; null until the host has been read (the server sends no score for nothing measured). */
    val health: Int?,
    val breaching: Boolean,
    val reachable: Boolean,
    /** What is over its limit, the worst first; null from a server too old to say. */
    val over: List<Over>?,
) {
    /** What a person calls the host: its name, else its address. */
    val label: String get() = name ?: host
}

/** `/api/health`: the server's own count, never re-derived here. */
data class HealthSummary(
    val total: Int,
    val healthy: Int,
    val breaching: Int,
    val unread: Int,
    /** Those of the unread whose link is down; null from a server too old to count them. */
    val unreachable: Int?,
)

/** Health and hosts, read together from one snapshot (`/api/overview`). */
data class Overview(
    val health: HealthSummary,
    val hosts: List<HostRow>,
)

/**
 * The two endpoints' JSON, read strictly: a field that is missing or of the
 * wrong type is refused with its name ([Malformed]), never defaulted -- a
 * defaulted `health` is exactly the made-up score the server stopped sending.
 * A field newer than the first servers is null when it is not there, and what
 * is shown then is what that server did say.
 */
object OverviewJson {
    class Malformed(
        message: String,
    ) : Exception(message)

    fun health(text: String): HealthSummary = read("/api/health") { health(JSONObject(text)) }

    fun hosts(text: String): List<HostRow> = read("/api/hosts") { hosts(JSONArray(text)) }

    /** `/api/overview`: `{"health": <health>, "hosts": <hosts>}`, both from one snapshot. */
    fun overview(text: String): Overview =
        read("/api/overview") {
            val o = JSONObject(text)
            Overview(
                health(o.need("health") as? JSONObject ?: throw JSONException("health is not an object")),
                hosts(o.array("hosts")),
            )
        }

    private fun health(o: JSONObject): HealthSummary =
        HealthSummary(
            total = o.int("total"),
            healthy = o.int("healthy"),
            breaching = o.int("breaching"),
            unread = o.int("unread"),
            unreachable = if (o.has("unreachable")) o.int("unreachable") else null,
        )

    private fun hosts(array: JSONArray): List<HostRow> = (0 until array.length()).map { i -> row(array.getJSONObject(i)) }

    private fun row(o: JSONObject): HostRow =
        HostRow(
            host = o.string("host"),
            name = if (o.isNull("name")) null else o.string("name"),
            port = o.int("port"),
            hasReading = o.bool("has_snapshot"),
            health = if (o.isNull("health")) null else o.int("health"),
            breaching = o.bool("breaching"),
            reachable = o.bool("reachable"),
            over = if (o.has("over")) over(o.array("over")) else null,
        )

    private fun over(array: JSONArray): List<Over> =
        (0 until array.length()).map { i ->
            val o = array.getJSONObject(i)
            Over(
                what = o.string("what"),
                mount = if (o.isNull("mount")) null else o.string("mount"),
                percent = o.number("pct"),
            )
        }

    private fun <T> read(
        endpoint: String,
        parse: () -> T,
    ): T =
        try {
            parse()
        } catch (e: JSONException) {
            throw Malformed("$endpoint: ${e.message}")
        }

    private fun JSONObject.need(key: String): Any {
        if (!has(key)) throw JSONException("missing field $key")
        return get(key)
    }

    private fun JSONObject.int(key: String): Int = need(key) as? Int ?: throw JSONException("$key is not a whole number")

    private fun JSONObject.number(key: String): Double = (need(key) as? Number ?: throw JSONException("$key is not a number")).toDouble()

    private fun JSONObject.array(key: String): JSONArray = need(key) as? JSONArray ?: throw JSONException("$key is not an array")

    private fun JSONObject.bool(key: String): Boolean = need(key) as? Boolean ?: throw JSONException("$key is not true or false")

    private fun JSONObject.string(key: String): String = need(key) as? String ?: throw JSONException("$key is not a string")
}
