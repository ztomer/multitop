package com.ztomer.multitop.android.pairing

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class PairingPayloadTest {
    private val token = "ab".repeat(TOKEN_HEX_LEN / 2)
    private val cert = Fixtures.payloadCert("server")
    private val good =
        "multitop://pair?v=1&addr=203.0.113.20:8443&token=$token&sha256=${Fixtures.SERVER_SHA256}&cert=$cert"

    private fun refused(text: String): PairingPayload.Refused {
        val result = PairingPayload.parse(text)
        assertTrue(result is PairingPayload.Refused, "accepted a payload it must refuse: $text")
        return result as PairingPayload.Refused
    }

    @Test
    fun `a well-formed payload yields the address, token and pin`() {
        val result = PairingPayload.parse(good)
        assertTrue(result is PairingPayload.Parsed, "refused a good payload: $result")
        val pairing = (result as PairingPayload.Parsed).pairing
        assertEquals("203.0.113.20", pairing.host)
        assertEquals(PORT, pairing.port)
        assertEquals(token, pairing.token)
        assertEquals(Fixtures.SERVER_SHA256, pairing.pin.hex)
        assertEquals(Fixtures.certificate("server"), pairing.certificate)
    }

    @Test
    fun `the pairing string the server printed parses to the certificate it made`() {
        // The cross-language contract: rust_server_pairing.txt is byte for byte what
        // `multitop --serve` prints for rust_server.pem (the Rust test fails otherwise).
        val printed = Fixtures.text("rust_server_pairing.txt").trim()
        val result = PairingPayload.parse(printed)
        assertTrue(result is PairingPayload.Parsed, "refused the server's own payload: $result")
        val pairing = (result as PairingPayload.Parsed).pairing
        assertEquals("203.0.113.20", pairing.host)
        assertEquals(PORT, pairing.port)
        assertEquals(Fixtures.certificate(Fixtures.RUST_SERVER), pairing.certificate)
        assertTrue(printed.contains("&sha256=${pairing.pin.hex}&"), printed)
    }

    @Test
    fun `a fingerprint that disagrees with the certificate is refused`() {
        val result = refused(good.replace(Fixtures.SERVER_SHA256, Fixtures.OTHER_SHA256))
        assertTrue(result.reason.contains("does not match"), result.reason)
    }

    @Test
    fun `a certificate that is not one, or not base64url, is refused`() {
        refused(good.replace(cert, cert.drop(CHOP)))
        refused(good.replace(cert, "$cert=="))
        refused(good.replace(cert, "$cert+"))
    }

    @Test
    fun `the token never reaches toString`() {
        val pairing = (PairingPayload.parse(good) as PairingPayload.Parsed).pairing
        assertTrue(token !in pairing.toString())
    }

    @Test
    fun `a bracketed IPv6 address keeps its host without the brackets`() {
        val result = PairingPayload.parse(good.replace("203.0.113.20", "[fd00::20]"))
        assertEquals("fd00::20", (result as PairingPayload.Parsed).pairing.host)
    }

    @Test
    fun `surrounding whitespace from a paste is tolerated, nothing else is`() {
        assertTrue(PairingPayload.parse("  $good\n") is PairingPayload.Parsed)
    }

    @Test
    fun `a payload without a pin is refused -- no pin, no pairing`() {
        refused(good.replace(Regex("&sha256=[^&]*"), ""))
    }

    @Test
    fun `each required field is required`() {
        for (field in listOf("v", "addr", "token", "sha256", "cert")) {
            val without = good.replace(Regex("[?&]$field=[^&]*"), "").replace("pair&", "pair?")
            refused(without)
        }
    }

    @Test
    fun `a field given twice is refused rather than one of them picked`() {
        refused("$good&sha256=${Fixtures.OTHER_SHA256}")
    }

    @Test
    fun `an unknown field or version is refused, not ignored`() {
        refused("$good&insecure=1")
        refused(good.replace("v=1", "v=2"))
    }

    @Test
    fun `the scheme and path are exact`() {
        refused(good.replace("multitop://", "https://"))
        refused(good.replace("//pair?", "//pairing?"))
    }

    @Test
    fun `a pin that is not 64 lowercase hex digits is refused`() {
        refused(good.replace(Fixtures.SERVER_SHA256, Fixtures.SERVER_SHA256.dropLast(2)))
        refused(good.replace(Fixtures.SERVER_SHA256, Fixtures.SERVER_SHA256.uppercase()))
        refused(good.replace(Fixtures.SERVER_SHA256, Fixtures.SERVER_SHA256.chunked(2).joinToString(":")))
    }

    @Test
    fun `a token that is not 64 lowercase hex digits is refused`() {
        refused(good.replace(token, token.drop(2)))
        refused(good.replace(token, "zz" + token.drop(2)))
    }

    @Test
    fun `an address needs a host and a port in range`() {
        refused(good.replace("203.0.113.20:8443", "203.0.113.20"))
        refused(good.replace("203.0.113.20:8443", ":8443"))
        refused(good.replace(":8443", ":0"))
        refused(good.replace(":8443", ":65536"))
        refused(good.replace(":8443", ":84x3"))
        refused(good.replace("203.0.113.20", "host name"))
    }

    /** No run of [LEAK] characters of the pasted fields is in what the screen shows. */
    private fun repeatsNothingOf(
        pasted: String,
        reason: String,
    ) {
        val values = pasted.removePrefix(PairingPayload.PREFIX).windowed(LEAK).toSet()
        assertEquals(emptyList<String>(), reason.windowed(LEAK).filter { it in values }, reason)
    }

    @Test
    fun `a text cut anywhere gives one plain sentence that repeats none of it`() {
        for (length in PairingPayload.PREFIX.length until good.length) {
            val cut = good.take(length)
            val reason = refused(cut).reason
            assertEquals("The pairing text is cut or has extra text. Copy all of it again.", reason, "cut at $length")
            repeatsNothingOf(cut, reason)
        }
    }

    @Test
    fun `a text with extra lines gives the same sentence and repeats none of it`() {
        val half = token.length / 2
        val pastes =
            listOf(
                "$good\nsecret-after",
                "secret before\n$good",
                "$good&secret-field",
                "$good&secret=1",
                "$good\n$good",
                good.replace(token, token.take(half) + "\n" + token.drop(half)),
                good.replace(token, token.take(half) + "&" + token.drop(half)),
                good.replace("&sha256", "\n&sha256"),
            )
        for (paste in pastes) {
            val reason = refused(paste).reason
            assertEquals(PairingPayload.BROKEN, reason)
            repeatsNothingOf(paste, reason)
        }
    }

    @Test
    fun `another version or another text is named without repeating it`() {
        val version = refused(good.replace("v=1", "v=secret")).reason
        assertTrue(version.contains("version") && "secret" !in version, version)
        val foreign = refused("https://example.com/secret").reason
        assertTrue(foreign.contains("not a multitop pairing") && "secret" !in foreign, foreign)
    }

    private companion object {
        const val TOKEN_HEX_LEN = 64
        const val PORT = 8443
        const val CHOP = 40

        /** Shorter runs ("pair", "text") are ordinary words. */
        const val LEAK = 6
    }
}
