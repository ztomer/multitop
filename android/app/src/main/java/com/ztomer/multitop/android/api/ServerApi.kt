package com.ztomer.multitop.android.api

import com.ztomer.multitop.android.pairing.Pairing
import com.ztomer.multitop.android.pairing.PinnedTls
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLException

/** The outcome of one read: the overview, or why there is none, in words a person can act on. */
sealed interface Fetch {
    data class Read(
        val overview: Overview,
    ) : Fetch

    data class Failed(
        val reason: String,
    ) : Fetch

    /** Not attempted: this phone has not allowed the app on the local network ([LocalNetwork]). */
    data object NoLocalNetwork : Fetch
}

/**
 * The API of the paired `multitop --serve`: `/api/overview` (its
 * `/api/health` and `/api/hosts` from one snapshot), over [PinnedTls] and nothing else. The socket factory trusts
 * only the pinned certificate and the verifier requires the leaf to BE it; the
 * host name is not checked, because the LAN address may change and the pin may
 * not. There is no plain-HTTP path to fall back to (the manifest forbids
 * cleartext as well).
 *
 * [allowed] is read before every exchange: without it no socket is opened and
 * the answer is NoLocalNetwork (MON.LOCALNET), never a timeout. It has no
 * default, so no caller can forget the permission.
 */
class ServerApi internal constructor(
    private val pairing: Pairing,
    private val allowed: () -> Boolean,
    private val timeoutMs: Int,
    transport: Transport?,
) {
    constructor(pairing: Pairing, allowed: () -> Boolean, timeoutMs: Int = TIMEOUT_MS) :
        this(pairing, allowed, timeoutMs, null)

    /** One GET of a path on the paired server: its status code and body. Tests stand in a server here. */
    internal fun interface Transport {
        fun exchange(path: String): Pair<Int, String>
    }

    private val transport: Transport = transport ?: Transport(::https)

    private val tls by lazy { PinnedTls.context(pairing.certificate).socketFactory }

    /**
     * Health and hosts in ONE request, `/api/overview`, which the server reads
     * under one lock: two requests let a reading land between them, and the
     * count disagreed with the rows for a refresh (MON.OVERVIEWONEREAD).
     */
    fun overview(): Fetch =
        try {
            Fetch.Read(OverviewJson.overview(get("/api/overview")))
        } catch (_: NotAllowed) {
            Fetch.NoLocalNetwork
        } catch (e: Refused) {
            Fetch.Failed(e.message.orEmpty())
        } catch (e: OverviewJson.Malformed) {
            Fetch.Failed("the server answered something this app cannot read (${e.message})")
        } catch (e: SSLException) {
            // A handshake the pinned trust store refused, or a leaf the pin refused.
            Fetch.Failed(
                "the server at $where did not present the paired certificate " +
                    "(${e.javaClass.simpleName}): if it was re-keyed, pair again",
            )
        } catch (e: IOException) {
            Fetch.Failed("could not reach $where: ${e.message ?: e.javaClass.simpleName}")
        }

    private val where: String
        get() = "${bracketed(pairing.host)}:${pairing.port}"

    private class Refused(
        message: String,
    ) : IOException(message)

    private class NotAllowed : IOException(LocalNetwork.PERMISSION)

    private fun get(path: String): String {
        if (!allowed()) throw NotAllowed()
        val (code, body) = transport.exchange(path)
        if (code == HttpURLConnection.HTTP_UNAUTHORIZED) {
            throw Refused("the server at $where refused this phone's token: pair again")
        }
        if (code != HttpURLConnection.HTTP_OK) throw Refused("the server at $where answered $path with HTTP $code")
        return body
    }

    private fun https(path: String): Pair<Int, String> {
        val url = URI("https", null, bracketed(pairing.host), pairing.port, path, null, null).toURL()
        val connection = url.openConnection() as? HttpsURLConnection ?: throw IOException("$url is not HTTPS")
        connection.sslSocketFactory = tls
        connection.hostnameVerifier = PinnedTls.verifier(pairing.pin)
        connection.connectTimeout = timeoutMs
        connection.readTimeout = timeoutMs
        connection.instanceFollowRedirects = false
        connection.useCaches = false
        connection.requestMethod = "GET"
        connection.setRequestProperty("Authorization", "Bearer ${pairing.token}")
        connection.setRequestProperty("Accept", "application/json")
        try {
            val code = connection.responseCode
            val stream = if (code < HttpURLConnection.HTTP_BAD_REQUEST) connection.inputStream else connection.errorStream
            val body = stream?.use { it.readBytes().toString(Charsets.UTF_8) }.orEmpty()
            return code to body
        } finally {
            connection.disconnect()
        }
    }

    private companion object {
        const val TIMEOUT_MS = 10_000

        fun bracketed(host: String): String = if (':' in host) "[$host]" else host
    }
}
