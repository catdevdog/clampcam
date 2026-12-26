package app.clampcam.link

import java.net.InetAddress
import java.net.Socket
import java.security.KeyStore
import java.security.cert.X509Certificate
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509TrustManager
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFails
import kotlin.test.assertNull
import kotlin.test.assertTrue

class SecureServerTest {
    private val phone = Identity.create()
    private val pc = Identity.create()
    private val allowed = mutableSetOf(pc.id)
    private val served = LinkedBlockingQueue<String>()
    private val server = SecureServer(phone, { it in allowed }, port = 0) { link ->
        served += link.pcId
        link.socket.outputStream.write(link.socket.inputStream.read())
    }

    @AfterTest
    fun close() = server.close()

    private fun context(identity: Identity?): SSLContext {
        val store = KeyStore.getInstance(KeyStore.getDefaultType()).apply {
            load(null, null)
            identity?.let { setKeyEntry("pc", it.key, CharArray(0), arrayOf(it.certificate)) }
        }
        val keys = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm())
        keys.init(store, CharArray(0))
        val trust = object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<X509Certificate>, type: String) = Unit
            override fun checkServerTrusted(chain: Array<X509Certificate>, type: String) =
                assertEquals(phone.id, chain[0].id())

            override fun getAcceptedIssuers() = emptyArray<X509Certificate>()
        }
        return SSLContext.getInstance("TLS").apply { init(keys.keyManagers, arrayOf(trust), null) }
    }

    private fun talk(context: SSLContext, version: String = "TLSv1.3"): Int =
        (context.socketFactory.createSocket(InetAddress.getLoopbackAddress(), server.port) as SSLSocket).use {
            it.soTimeout = 3000
            it.enabledProtocols = arrayOf(version)
            it.outputStream.write(42)
            it.inputStream.read()
        }

    @Test
    fun registeredPcIsServed() {
        assertEquals(42, talk(context(pc)))
        assertEquals(pc.id, served.poll(1, TimeUnit.SECONDS))
    }

    @Test
    fun othersAreRefusedBeforeAnythingIsSent() {
        for (stranger in listOf(Identity.create(), null)) assertRefused { talk(context(stranger)) }
        assertRefused { talk(context(pc), "TLSv1.2") }
        assertNull(served.poll())
    }

    @Test
    fun aRemovedPcCannotResumeItsOldSession() {
        val context = context(pc)
        assertEquals(42, talk(context))
        served.clear()
        allowed.clear()
        assertRefused { talk(context) }
        assertNull(served.poll())
    }

    @Test
    fun silentConnectionsDoNotBlockOthers() {
        val silent = List(3) { Socket(InetAddress.getLoopbackAddress(), server.port) }
        assertEquals(42, talk(context(pc)))
        silent.forEach(Socket::close)
    }

    @Test
    fun identitySurvivesSaving() {
        val again = Identity.load(phone.save())
        assertEquals(phone.id, again.id)
        assertEquals(phone.certificate, again.certificate)
        again.certificate.verify(again.certificate.publicKey)
        assertTrue(Identity.create().id != phone.id)
        assertFails { Identity.load("{}") }
    }

    private fun assertRefused(block: () -> Int) = assertEquals(-1, runCatching(block).getOrDefault(-1))
}
