package app.clampcam.link

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import java.net.InetAddress

class TetherTest {
    @Test
    fun onlyUsbInterfacesCount() {
        for (name in listOf("rndis0", "ncm0", "usb0")) assertTrue(isTether(name), name)
        for (name in listOf("wlan0", "rmnet_data0", "ap0", "lo", "usb_audio")) assertFalse(isTether(name), name)
    }

    @Test
    fun loopbackIsNotTethering() = assertNull(tetherAddress(InetAddress.getLoopbackAddress()))
}
