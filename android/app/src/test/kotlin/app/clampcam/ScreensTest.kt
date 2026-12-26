package app.clampcam

import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.SystemClock
import android.util.Size
import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.clampcam.link.Event
import app.clampcam.link.Lens
import app.clampcam.link.PairedPc
import app.clampcam.link.Route
import app.clampcam.link.StopReason
import app.clampcam.ui.App
import app.clampcam.ui.AppActions
import app.clampcam.ui.Scan
import app.clampcam.ui.Setup
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private const val PHONE = "ko-w390dp-h844dp-port-xhdpi"
private const val PHONE_NIGHT = "ko-w390dp-h844dp-port-night-xhdpi"
private const val PHONE_WIDE = "ko-w844dp-h390dp-land-xhdpi"

/** 화면마다 그림을 `build/screens`에 저장하고 버튼 동작을 확인. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = PHONE)
class ScreensTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private val lenses = listOf(
        Lens("back", "back", 0.6f, 10f, listOf(listOf(1920, 1080)), 60, true),
        Lens("front", "front", 1f, 4f, listOf(listOf(1920, 1080)), 30, false),
    )

    private fun live() = LinkState(
        "작업실 PC", Route.USB, lenses, Event.State(true, "back", 1920, 1080, 30), SystemClock.elapsedRealtime() - 724_000,
    )

    private val office = PairedPc("a", "작업실 PC")

    private fun show(
        name: String,
        setup: Setup,
        link: LinkState,
        actions: AppActions = AppActions(),
        wifi: WifiState = WifiState(address = "192.168.0.5"),
        scan: Scan? = null,
    ) {
        compose.setContent {
            CompositionLocalProvider(LocalInspectionMode provides true) { App(setup, link, wifi, scan, actions) }
        }
        save(name)
    }

    private fun save(name: String) {
        val file = File("build/screens/$name.png").apply { parentFile!!.mkdirs() }
        compose.waitForIdle()
        val view = compose.activity.window.decorView
        val image = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
        compose.runOnUiThread { view.draw(Canvas(image)) }
        file.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun firstLaunch() {
        var asked = 0
        show("setup-permission", Setup(), LinkState(), AppActions(allowCamera = { asked++ }))
        compose.onNodeWithText("카메라 허용").performClick()
        assertEquals(1, asked)
        compose.onAllNodesWithText("개발자 옵션 열기").assertCountEquals(0)
    }

    @Test
    fun developerOptionsAreOff() {
        var opened = 0
        show("setup-developer", Setup(camera = true), LinkState(), AppActions(openAboutPhone = { opened++ }))
        compose.onNodeWithText("USB 케이블").performClick()
        save("setup-developer")
        compose.onNodeWithText("휴대전화 정보 열기").performClick()
        assertEquals(1, opened)
    }

    @Test
    @Config(qualifiers = PHONE_WIDE)
    fun cableIsMissing() {
        show("setup-cable-wide", Setup(true, false, true, true), LinkState())
        compose.onNodeWithText("USB 케이블").performClick()
        save("setup-cable-wide")
    }

    @Test
    @Config(qualifiers = PHONE_NIGHT)
    fun waitingForPc() = show("setup-pc-night", Setup(true, false, true, true, true), LinkState())

    @Test
    @Config(fontScale = 1.6f)
    fun largeText() = show("setup-large-text", Setup(), LinkState())

    @Test
    fun noWifi() {
        var opened = 0
        show(
            "wifi-off", Setup(camera = true), LinkState(), AppActions(openWifiSettings = { opened++ }),
            wifi = WifiState(),
        )
        compose.onNodeWithText("Wi-Fi 설정 열기").performClick()
        assertEquals(1, opened)
    }

    @Test
    fun scanningPairsWithAPc() {
        var scans = 0
        show("wifi-pair", Setup(camera = true), LinkState(), AppActions(scan = { scans++ }))
        compose.onNodeWithText("QR 코드 스캔").performClick()
        assertEquals(1, scans)
    }

    @Test
    fun waitingForThePcToFindThisPhone() {
        var cancelled = 0
        show(
            "wifi-waiting", Setup(camera = true), LinkState(), AppActions(cancelPairing = { cancelled++ }),
            wifi = WifiState(waiting = true, address = "192.168.0.5"),
        )
        compose.onNodeWithText("192.168.0.5", substring = true).assertExists()
        compose.onNodeWithText("취소").performClick()
        assertEquals(1, cancelled)
    }

    @Test
    @Config(qualifiers = PHONE_NIGHT)
    fun pairedPcsCanBeRemoved() {
        val removed = mutableListOf<PairedPc>()
        val home = PairedPc("b", "거실에 있는 아주 긴 이름의 컴퓨터 DESKTOP-4F9K2LM")
        show(
            "wifi-paired-night", Setup(camera = true), LinkState(), AppActions(forget = { removed += it }),
            wifi = WifiState(listOf(office, home), address = "192.168.0.5"),
        )
        compose.onAllNodesWithText("등록 해제")[0].performClick()
        assertEquals(listOf(office), removed)
    }

    /** 이미 케이블로 쓰던 사람에게는 케이블 안내를 먼저 보여 줌. */
    @Test
    fun cableUsersSeeTheCableStepsFirst() {
        show("setup-cable-first", Setup(true, false, true, true, true), LinkState())
        compose.onNodeWithText("USB 디버깅 켜기").assertExists()
    }

    @Test
    fun scan() {
        var cancelled = 0
        show(
            "scan", Setup(camera = true), LinkState(), AppActions(cancelScan = { cancelled++ }),
            scan = Scan(Size(1280, 960)),
        )
        compose.onNodeWithText("취소").performClick()
        assertEquals(1, cancelled)
    }

    /** 카메라 화면이 길어도 안내와 버튼이 밀려나지 않아야 함. */
    @Test
    @Config(qualifiers = "ko-w360dp-h592dp-xhdpi")
    fun scanOnAShortScreen() {
        show("scan-short", Setup(camera = true), LinkState(), scan = Scan(Size(1280, 720)))
        compose.onNodeWithText("PC 화면에 나온 코드를 비추세요.").assertIsDisplayed()
        compose.onNodeWithText("취소").assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = PHONE_WIDE)
    fun scanWide() = show(
        "scan-wide", Setup(camera = true), LinkState(), scan = Scan(Size(1280, 960), Scan.Problem.OTHER_CODE),
    )

    @Test
    fun cameraInUse() = show(
        "connected-in-use",
        Setup(true, false, true, true, true),
        LinkState("작업실 PC", lenses = lenses, camera = Event.State(false, "back", reason = StopReason.CAMERA_IN_USE)),
    )

    @Test
    fun liveControls() {
        val calls = mutableListOf<Any>()
        val actions = AppActions(stop = { calls += "stop" }, switchLens = { calls += it.id }, setZoom = { calls += it })
        compose.mainClock.autoAdvance = false
        show("live", Setup(), live().copy(route = Route.WIFI), actions)
        compose.onNodeWithText("작업실 PC, Wi-Fi로 연결됨").assertExists()
        compose.onNodeWithText("2×").performClick()
        compose.onNodeWithText("전면 카메라").performClick()
        compose.onNodeWithText("송출 중지").performClick()
        assertEquals(listOf(2f, "front", "stop"), calls)
    }

    @Test
    @Config(qualifiers = PHONE_WIDE)
    fun liveWide() {
        compose.mainClock.autoAdvance = false
        show("live-wide", Setup(), live())
    }

    @Test
    fun screenDimsAndWakes() {
        val dims = mutableListOf<Boolean>()
        compose.mainClock.autoAdvance = false
        show("live-before-dim", Setup(), live(), AppActions(dim = { dims += it }))
        compose.mainClock.advanceTimeBy(11_000)
        save("dim")
        compose.onNodeWithText("화면을 누르면 다시 켜집니다").performClick()
        compose.mainClock.advanceTimeBy(500)
        compose.onNodeWithText("송출 중지").assertExists()
        assertEquals(true, true in dims)
        assertEquals(false, dims.last())
    }
}
