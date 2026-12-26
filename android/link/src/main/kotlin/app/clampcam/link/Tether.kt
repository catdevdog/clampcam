package app.clampcam.link

import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface
import java.net.SocketException

private val NAMES = Regex("(rndis|ncm|usb)\\d+")

/** USB 테더링에 쓰는 네트워크 장치의 이름인지. */
internal fun isTether(name: String) = NAMES.matches(name)

/**
 * USB 테더링으로 연결된 PC에서 이 폰에 접속할 때 쓰는 주소. 테더링이 꺼져 있으면 null.
 *
 * [only]를 주면 그 주소가 테더링 주소일 때만 돌려줌.
 */
fun tetherAddress(only: InetAddress? = null): String? = try {
    NetworkInterface.getNetworkInterfaces().asSequence()
        .filter { isTether(it.name) && it.isUp }
        .flatMap { it.inetAddresses.asSequence() }
        .firstOrNull { it is Inet4Address && (only == null || it == only) }
        ?.hostAddress
} catch (_: SocketException) {
    null
}
