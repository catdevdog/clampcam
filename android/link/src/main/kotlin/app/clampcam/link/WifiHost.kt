package app.clampcam.link

import java.io.Closeable
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.builtins.ListSerializer

/** 폰이 네트워크에 자신을 알리는 이름. */
const val SERVICE_TYPE = "_clampcam._tcp"

private const val SILENCE_MS = 5000

@Serializable
data class PairedPc(val id: String, val name: String)

/** 등록한 PC와, QR 코드를 읽고 접속을 기다리는 PC. 여러 스레드에서 호출될 수 있음. */
class PcBook(saved: String?, private val save: (String) -> Unit, private val onChange: () -> Unit) {
    @Volatile
    var pcs: List<PairedPc> = saved?.let(::load).orEmpty()
        private set

    /** QR 코드를 읽은 뒤 PC가 접속할 때까지의 값. */
    @Volatile
    var waiting: PairingCode? = null
        private set

    fun allowed(pcId: String) = pcs.any { it.id == pcId } || waiting?.pcId == pcId

    fun scanned(code: PairingCode?) {
        waiting = code
        onChange()
    }

    fun forget(pcId: String) = change { pcs -> pcs.filter { it.id != pcId } }

    /** QR 코드를 본 폰이라는 증거를 붙임. */
    internal fun sign(hello: PhoneHello, pcId: String): PhoneHello {
        val code = waiting?.takeIf { it.pcId == pcId } ?: return hello
        return hello.copy(proof = code.proof(hello.id ?: return hello))
    }

    internal fun paired(pcId: String, name: String) {
        // 증거를 보낸 연결일 때만 등록이 끝난 것임.
        if (waiting?.pcId != pcId) return
        waiting = null
        change { pcs -> listOf(PairedPc(pcId, name)) + pcs.filter { it.id != pcId } }
    }

    private fun change(edit: (List<PairedPc>) -> List<PairedPc>) {
        synchronized(this) {
            pcs = edit(pcs)
            save(LinkJson.encodeToString(LIST, pcs))
        }
        onChange()
    }

    private companion object {
        val LIST = ListSerializer(PairedPc.serializer())

        /** 읽을 수 없으면 빈 목록. PC에서 다시 등록하면 됨. */
        fun load(saved: String): List<PairedPc>? = try {
            LinkJson.decodeFromString(LIST, saved)
        } catch (_: SerializationException) {
            null
        }
    }
}

/** 네트워크로 접속한 PC에 영상을 보냄. */
class WifiHost(
    private val identity: Identity,
    private val book: PcBook,
    private val hub: PhoneHub,
    private val hello: () -> PhoneHello,
    private val clockUs: () -> Long,
    port: Int = WIFI_PORT,
) : Closeable {
    private val server = SecureServer(identity, book::allowed, port, ::serve)
    val port get() = server.port

    /** 네트워크에 함께 알릴 값. 폰의 이름은 알리지 않음. */
    fun properties(): Map<String, String> = buildMap {
        put("id", identity.id.take(16))
        book.waiting?.let { put("pair", it.hint) }
    }

    private fun serve(link: SecureLink) {
        // PC는 1초마다 PING을 보냄.
        link.socket.soTimeout = SILENCE_MS
        PhoneSession(
            input = link.socket.inputStream,
            output = link.socket.outputStream,
            hello = book.sign(hello(), link.pcId),
            route = if (tetherAddress(link.socket.localAddress) != null) Route.USB else Route.WIFI,
            hub = hub,
            clockUs = clockUs,
            pcId = link.pcId,
            onPair = { book.paired(link.pcId, it.name) },
            disconnect = link::disconnect,
        ).run()
    }

    override fun close() = server.close()
}
