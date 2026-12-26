package app.clampcam.link

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.serialization.KSerializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** Rust와 같은 테스트 데이터를 사용. */
@OptIn(ExperimentalStdlibApi::class)
class VectorsTest {
    private val vectors = LinkJson.parseToJsonElement(File(System.getProperty("vectors")).readText()).jsonObject

    @Test
    fun binaryFrames() {
        for (v in vectors.getValue("binary").jsonArray.map { it.jsonObject }) {
            val name = v.text("name")
            val bytes = v.text("frame").hexToByteArray()
            val frame = ByteArrayInputStream(bytes).readFrame()!!
            assertEquals(v.getValue("kind").jsonPrimitive.int, frame.kind, name)
            assertEquals(v.getValue("flags").jsonPrimitive.int, frame.flags, name)
            assertContentEquals(v.text("payload").hexToByteArray(), frame.payload, name)
            assertContentEquals(bytes, ByteArrayOutputStream().also { it.writeFrame(frame) }.toByteArray(), name)
        }
    }

    @Test
    fun jsonMessagesSurviveARoundTrip() {
        for (v in vectors.getValue("json").jsonArray.map { it.jsonObject }) {
            val json = v.getValue("json")
            val back = when (val type = v.text("as")) {
                "pc_hello" -> roundTrip(PcHello.serializer(), json)
                "phone_hello" -> roundTrip(PhoneHello.serializer(), json)
                "command" -> roundTrip(Command.serializer(), json)
                "event" -> roundTrip(Event.serializer(), json)
                "error" -> roundTrip(ErrorMessage.serializer(), json)
                else -> error(type)
            }
            assertTrue(close(json, back), "${v.text("name")}: $json != $back")
        }
    }

    @Test
    fun pairingCode() {
        val v = vectors.getValue("pairing").jsonObject
        val code = PairingCode.parse(v.text("qr"))!!
        assertEquals(v.text("pc_id"), code.pcId)
        assertEquals(v.text("hint"), code.hint)
        assertEquals(v.text("proof"), code.proof(v.text("phone_id")))
        for (other in listOf("https://example.com", "clampcam:1:", "clampcam:1:AAAA", "clampcam:1:한글", "clampcam:2:AAAA")) {
            assertNull(PairingCode.parse(other), other)
        }
    }

    @Test
    fun brokenInput() {
        assertNull(ByteArrayInputStream(byteArrayOf()).readFrame())
        assertFailsWith<IOException> { ByteArrayInputStream(byteArrayOf(1, 0, 0)).readFrame() }
        assertFailsWith<IOException> { ByteArrayInputStream("02000000ffffffff".hexToByteArray()).readFrame() }
        assertFailsWith<IOException> { ByteArrayInputStream("0200000000100000".hexToByteArray()).readFrame() }
    }

    private fun JsonObject.text(key: String) = getValue(key).jsonPrimitive.content

    private fun <T> roundTrip(type: KSerializer<T>, json: JsonElement): JsonElement =
        LinkJson.encodeToJsonElement(type, LinkJson.decodeFromJsonElement(type, json))

    private fun close(a: JsonElement, b: JsonElement): Boolean = when {
        a is JsonArray && b is JsonArray -> a.size == b.size && a.zip(b).all { (x, y) -> close(x, y) }
        a is JsonObject && b is JsonObject -> a.keys == b.keys && a.all { (k, x) -> close(x, b.getValue(k)) }
        a is JsonPrimitive && b is JsonPrimitive && !a.isString && a.doubleOrNull != null ->
            kotlin.math.abs(a.doubleOrNull!! - b.doubleOrNull!!) < 1e-6
        else -> a == b
    }
}
