package app.clampcam.link

import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.LuminanceSource
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.Base64
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

private const val PREFIX = "clampcam:1:"
private const val ID_BYTES = 32
private const val TOKEN_BYTES = 16

/**
 * PC 화면의 QR 코드에 담긴 값.
 *
 * 폰은 [pcId]로 PC를 확인하고, PC는 [proof]로 QR 코드를 본 폰인지 확인함.
 */
@OptIn(ExperimentalStdlibApi::class)
class PairingCode private constructor(val pcId: String, private val token: ByteArray) {
    /** 네트워크에 알려도 [token]을 알아낼 수 없는 값. PC가 이 값으로 폰을 찾음. */
    val hint: String = sha256("clampcam-find".encodeToByteArray() + token).copyOf(8).toHexString()

    /** 두 인증서를 함께 넣어, 중간에서 가로챈 값을 다른 연결에 쓸 수 없게 함. */
    fun proof(phoneId: String): String = Mac.getInstance("HmacSHA256").run {
        init(SecretKeySpec(token, "HmacSHA256"))
        update("clampcam-pair".encodeToByteArray())
        update(pcId.hexToByteArray())
        update(phoneId.hexToByteArray())
        doFinal().toHexString()
    }

    companion object {
        /** Clampcam QR 코드가 아니면 null. */
        fun parse(text: String): PairingCode? {
            if (!text.startsWith(PREFIX)) return null
            val bytes = try {
                Base64.getUrlDecoder().decode(text.removePrefix(PREFIX))
            } catch (_: IllegalArgumentException) {
                return null
            }
            if (bytes.size != ID_BYTES + TOKEN_BYTES) return null
            return PairingCode(bytes.copyOf(ID_BYTES).toHexString(), bytes.copyOfRange(ID_BYTES, bytes.size))
        }
    }
}

/** 밝기 값으로 된 그림에서 QR 코드를 찾음. */
class QrReader {
    private val reader = QRCodeReader()
    private val hints = mapOf(
        DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
        DecodeHintType.TRY_HARDER to true,
    )

    /** @param stride 한 줄의 바이트 수. */
    fun read(luma: ByteArray, stride: Int, width: Int, height: Int): String? {
        // ZXing은 코드가 화면을 가득 채우면 원본 크기에서 자주 못 읽고, 작게 보이면 줄인 크기에서 못 읽음.
        return read(half(luma, stride, width, height))
            ?: read(PlanarYUVLuminanceSource(luma, stride, height, 0, 0, width, height, false))
    }

    // 터미널 색에 따라 밝고 어두움이 뒤집힐 수 있음.
    private fun read(source: LuminanceSource): String? =
        find(BinaryBitmap(HybridBinarizer(source))) ?: find(BinaryBitmap(HybridBinarizer(source.invert())))

    private fun half(luma: ByteArray, stride: Int, width: Int, height: Int): LuminanceSource {
        val w = width / 2
        val h = height / 2
        val out = ByteArray(w * h)
        for (y in 0 until h) for (x in 0 until w) {
            val i = 2 * (y * stride + x)
            val sum = (luma[i].toInt() and 255) + (luma[i + 1].toInt() and 255) +
                (luma[i + stride].toInt() and 255) + (luma[i + stride + 1].toInt() and 255)
            out[y * w + x] = (sum / 4).toByte()
        }
        return PlanarYUVLuminanceSource(out, w, h, 0, 0, w, h, false)
    }

    private fun find(image: BinaryBitmap): String? = try {
        reader.decode(image, hints).text
    } catch (_: ReaderException) {
        null
    } finally {
        reader.reset()
    }
}
