package app.clampcam.link

import java.io.Closeable
import java.io.IOException
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketException
import java.security.KeyStore
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLEngine
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509ExtendedTrustManager
import kotlin.concurrent.thread

/** 다른 프로그램과 겹치지 않으면 쓰는 포트. */
const val WIFI_PORT = 28470

private const val HANDSHAKE_MS = 5000
private const val MAX_HANDSHAKES = 4

/** 인증서를 확인한 PC와의 연결. */
class SecureLink(val pcId: String, val socket: SSLSocket, private val raw: Socket) {
    /** 막혀 있는 읽기와 쓰기를 모두 풂. TLS 소켓을 닫으면 쓰기가 끝나기를 기다릴 수 있어 아래 소켓을 끊음. */
    fun disconnect() {
        try {
            raw.shutdownInput()
            raw.shutdownOutput()
        } catch (_: IOException) {
            // 이미 끊김.
        }
    }
}

/**
 * 네트워크로 들어오는 접속을 받음. TLS 1.3으로 서로 확인하고, [allowed]가 아닌 PC는 거부.
 *
 * [serve]는 연결마다 다른 스레드에서 호출되고, 돌아오면 연결을 닫음.
 */
class SecureServer(
    identity: Identity,
    private val allowed: (pcId: String) -> Boolean,
    port: Int = WIFI_PORT,
    private val serve: (SecureLink) -> Unit,
) : Closeable {
    private val server = open(port)
    private val context = context(identity)

    // 확인되지 않은 접속이 스레드를 계속 늘리지 못하게 함.
    private val handshakes = Semaphore(MAX_HANDSHAKES)

    val port: Int get() = server.localPort

    init {
        thread(name = "clampcam-wifi", isDaemon = true) { listen() }
    }

    private fun listen() {
        while (true) {
            val socket = try {
                server.accept()
            } catch (_: IOException) {
                if (server.isClosed) return
                Thread.sleep(100)
                continue
            }
            if (!handshakes.tryAcquire()) {
                socket.close()
                continue
            }
            thread(name = "clampcam-link", isDaemon = true) {
                socket.use {
                    val link = try {
                        handshake(it)
                    } catch (_: IOException) {
                        null
                    } finally {
                        handshakes.release()
                    }
                    if (link != null) {
                        try {
                            serve(link)
                        } finally {
                            link.disconnect()
                            runCatching { link.socket.close() }
                        }
                    }
                }
            }
        }
    }

    private fun handshake(raw: Socket): SecureLink? {
        raw.tcpNoDelay = true
        // 시간 안에 끝내지 못하면 닫음. 조금씩 보내며 오래 끄는 접속도 막음.
        val done = CountDownLatch(1)
        thread(name = "clampcam-limit", isDaemon = true) {
            if (!done.await(HANDSHAKE_MS.toLong(), TimeUnit.MILLISECONDS)) raw.close()
        }
        try {
            // 이름을 비워 두면 주소의 이름을 네트워크에 물을 수 있어 숫자로 된 주소를 넣음.
            val socket = context.socketFactory.createSocket(raw, raw.inetAddress.hostAddress, raw.port, true) as SSLSocket
            socket.useClientMode = false
            socket.needClientAuth = true
            socket.enabledProtocols = arrayOf("TLSv1.3")
            socket.startHandshake()
            val pcId = (socket.session.peerCertificates.first() as X509Certificate).id()
            // 이전 연결 정보를 다시 쓴 접속은 인증서 확인을 건너뛰므로 여기서도 확인.
            return if (allowed(pcId)) SecureLink(pcId, socket, raw) else null
        } finally {
            done.countDown()
        }
    }

    override fun close() = server.close()

    private fun context(identity: Identity): SSLContext {
        val none = CharArray(0)
        val store = KeyStore.getInstance(KeyStore.getDefaultType()).apply {
            load(null, none)
            setKeyEntry("phone", identity.key, none, arrayOf(identity.certificate))
        }
        val keys = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm()).apply { init(store, none) }
        return SSLContext.getInstance("TLSv1.3").apply { init(keys.keyManagers, arrayOf(Pinned(allowed)), null) }
    }

    private companion object {
        fun open(port: Int): ServerSocket {
            val socket = ServerSocket().apply { reuseAddress = true }
            try {
                socket.bind(InetSocketAddress(port), 8)
            } catch (_: SocketException) {
                socket.bind(InetSocketAddress(0), 8)
            }
            return socket
        }
    }
}

/** 등록한 인증서만 믿음. 상대가 그 인증서의 키를 가졌는지는 TLS가 확인함. */
private class Pinned(private val allowed: (String) -> Boolean) : X509ExtendedTrustManager() {
    private fun check(chain: Array<X509Certificate>) {
        if (chain.isEmpty() || !allowed(chain[0].id())) throw CertificateException("등록되지 않은 PC")
    }

    override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String) = check(chain)
    override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String, socket: Socket) = check(chain)
    override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String, engine: SSLEngine) = check(chain)

    override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String) = refuse()
    override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String, socket: Socket) = refuse()
    override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String, engine: SSLEngine) = refuse()

    private fun refuse(): Nothing = throw CertificateException("폰은 접속하지 않음")

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}
