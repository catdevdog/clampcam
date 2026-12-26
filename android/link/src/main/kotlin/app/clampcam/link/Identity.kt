package app.clampcam.link

import java.io.ByteArrayInputStream
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.PrivateKey
import java.security.SecureRandom
import java.security.Signature
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.security.spec.ECGenParameterSpec
import java.security.spec.PKCS8EncodedKeySpec
import kotlinx.serialization.Serializable

/** 인증서의 SHA-256. 기기를 알아보는 번호로 씀. */
@OptIn(ExperimentalStdlibApi::class)
fun X509Certificate.id(): String = sha256(encoded).toHexString()

internal fun sha256(bytes: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(bytes)

/** 이 기기의 키와 자체 서명 인증서. */
class Identity private constructor(val key: PrivateKey, val certificate: X509Certificate) {
    val id = certificate.id()

    @Serializable
    private class Saved(val key: String, val certificate: String)

    @OptIn(ExperimentalStdlibApi::class)
    fun save(): String = LinkJson.encodeToString(
        Saved.serializer(),
        Saved(key.encoded.toHexString(), certificate.encoded.toHexString()),
    )

    @OptIn(ExperimentalStdlibApi::class)
    companion object {
        /** 읽을 수 없으면 예외. */
        fun load(text: String): Identity {
            val saved = LinkJson.decodeFromString(Saved.serializer(), text)
            val key = KeyFactory.getInstance("EC").generatePrivate(PKCS8EncodedKeySpec(saved.key.hexToByteArray()))
            return Identity(key, parse(saved.certificate.hexToByteArray()))
        }

        fun create(): Identity {
            val pair = KeyPairGenerator.getInstance("EC").run {
                initialize(ECGenParameterSpec("secp256r1"))
                generateKeyPair()
            }
            val body = certificateBody(pair.public.encoded)
            val signature = Signature.getInstance("SHA256withECDSA").run {
                initSign(pair.private)
                update(body)
                sign()
            }
            val bytes = der(SEQUENCE, body, ECDSA_SHA256, der(BIT_STRING, byteArrayOf(0) + signature))
            return Identity(pair.private, parse(bytes))
        }

        private fun parse(bytes: ByteArray) =
            CertificateFactory.getInstance("X.509").generateCertificate(ByteArrayInputStream(bytes)) as X509Certificate
    }
}

// Android에는 인증서를 만드는 공개 API가 없어 필요한 최소 형식만 직접 만듦 (RFC 5280).
private const val INTEGER = 0x02
private const val BIT_STRING = 0x03
private const val UTF8_STRING = 0x0c
private const val UTC_TIME = 0x17
private const val SEQUENCE = 0x30
private const val SET = 0x31
private const val VERSION = 0xa0

private val ECDSA_SHA256 = der(SEQUENCE, oid(0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02))
private val COMMON_NAME = oid(0x55, 0x04, 0x03)

private fun certificateBody(publicKey: ByteArray): ByteArray {
    // 양수이면서 맨 앞이 0이 아니어야 함.
    val serial = ByteArray(16).also(SecureRandom()::nextBytes)
    serial[0] = (serial[0].toInt() and 0x3f or 0x40).toByte()
    val name = der(SEQUENCE, der(SET, der(SEQUENCE, COMMON_NAME, der(UTF8_STRING, "Clampcam".encodeToByteArray()))))
    // 만료로 연결이 끊기지 않게 길게 잡음. 믿을지는 인증서의 지문으로 정함.
    val validity = der(
        SEQUENCE,
        der(UTC_TIME, "200101000000Z".encodeToByteArray()),
        der(UTC_TIME, "491231235959Z".encodeToByteArray()),
    )
    val v3 = der(VERSION, der(INTEGER, byteArrayOf(2)))
    return der(SEQUENCE, v3, der(INTEGER, serial), ECDSA_SHA256, name, validity, name, publicKey)
}

private fun oid(vararg bytes: Int) = der(0x06, ByteArray(bytes.size) { bytes[it].toByte() })

private fun der(tag: Int, vararg parts: ByteArray): ByteArray {
    val body = parts.fold(byteArrayOf(), ByteArray::plus)
    val length = when {
        body.size < 0x80 -> byteArrayOf(body.size.toByte())
        body.size < 0x100 -> byteArrayOf(0x81.toByte(), body.size.toByte())
        else -> byteArrayOf(0x82.toByte(), (body.size shr 8).toByte(), body.size.toByte())
    }
    return byteArrayOf(tag.toByte()) + length + body
}
