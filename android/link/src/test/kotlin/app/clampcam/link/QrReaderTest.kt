package app.clampcam.link

import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import java.util.Base64
import kotlin.random.Random
import kotlin.test.Test
import kotlin.test.assertEquals

class QrReaderTest {
    private val reader = QrReader()

    /** 폰을 가까이 대서 코드가 화면을 가득 채워도, 멀리서 작게 보여도 읽어야 함. */
    @Test
    fun readsSmallAndLargeCodes() {
        val random = Random(1)
        for (scale in listOf(4, 8, 13, 20)) for (inverted in listOf(false, true)) repeat(10) {
            val text = "clampcam:1:" + Base64.getUrlEncoder().withoutPadding().encodeToString(random.nextBytes(48))
            assertEquals(text, reader.read(photo(text, scale, inverted), STRIDE, WIDTH, HEIGHT), "한 칸 ${scale}픽셀, 반전 $inverted")
        }
    }

    @Test
    fun emptyViewHasNoCode() = assertEquals(null, reader.read(ByteArray(STRIDE * HEIGHT) { 90 }, STRIDE, WIDTH, HEIGHT))

    private fun photo(text: String, scale: Int, inverted: Boolean): ByteArray {
        val hints = mapOf(EncodeHintType.ERROR_CORRECTION to ErrorCorrectionLevel.L, EncodeHintType.MARGIN to 2)
        val code = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, hints)
        val left = (WIDTH - code.width * scale) / 2
        val top = (HEIGHT - code.height * scale) / 2
        return ByteArray(STRIDE * HEIGHT) { i ->
            val x = (i % STRIDE - left).floorDiv(scale)
            val y = (i / STRIDE - top).floorDiv(scale)
            when {
                x !in 0 until code.width || y !in 0 until code.height -> 50
                code[x, y] != inverted -> 41
                else -> 209.toByte()
            }
        }
    }

    private companion object {
        const val WIDTH = 1280
        const val HEIGHT = 960

        /** 줄 끝에 빈칸이 있는 기기도 있음. */
        const val STRIDE = 1312
    }
}
