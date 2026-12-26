package app.clampcam.link

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class PcBookTest {
    private var saved: String? = null
    private fun open() = PcBook(saved, save = { saved = it }, onChange = {})
    private val code = PairingCode.parse("clampcam:1:" + "A".repeat(64))!!

    @Test
    fun remembersPairedPcs() {
        val book = open()
        book.scanned(code)
        book.paired(code.pcId, "책상 PC")
        assertEquals(null, book.waiting)
        assertEquals(listOf(PairedPc(code.pcId, "책상 PC")), open().pcs)

        book.forget(code.pcId)
        assertFalse(open().allowed(code.pcId))
    }

    @Test
    fun onlyTheScannedPcIsPaired() {
        val book = open()
        book.paired(code.pcId, "모르는 PC")
        assertTrue(book.pcs.isEmpty())
    }

    /** 여기서 예외가 나면 앱을 열 때마다 종료됨. */
    @Test
    fun damagedFileStartsEmpty() {
        for (text in listOf("", "[{", "{}", "[{\"id\":1}]")) {
            saved = text
            assertTrue(open().pcs.isEmpty(), text)
        }
    }
}
