package app.clampcam

import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.SystemClock
import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.clampcam.link.Event
import app.clampcam.link.Lens
import app.clampcam.link.StopReason
import app.clampcam.ui.App
import app.clampcam.ui.AppActions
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
        "작업실 PC", lenses, Event.State(true, "back", 1920, 1080, 30), SystemClock.elapsedRealtime() - 724_000,
    )

    private fun show(name: String, setup: Setup, link: LinkState, actions: AppActions = AppActions()) {
        compose.setContent {
            CompositionLocalProvider(LocalInspectionMode provides true) { App(setup, link, actions) }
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
        compose.onNodeWithText("휴대전화 정보 열기").performClick()
        assertEquals(1, opened)
    }

    @Test
    @Config(qualifiers = PHONE_WIDE)
    fun cableIsMissing() = show("setup-cable-wide", Setup(true, false, true, true), LinkState())

    @Test
    @Config(qualifiers = PHONE_NIGHT)
    fun waitingForPc() = show("setup-pc-night", Setup(true, false, true, true, true), LinkState())

    @Test
    @Config(fontScale = 1.6f)
    fun largeText() = show("setup-large-text", Setup(), LinkState())

    @Test
    fun cameraInUse() = show(
        "connected-in-use",
        Setup(true, false, true, true, true),
        LinkState("작업실 PC", lenses, Event.State(false, "back", reason = StopReason.CAMERA_IN_USE)),
    )

    @Test
    fun liveControls() {
        val calls = mutableListOf<Any>()
        val actions = AppActions(stop = { calls += "stop" }, switchLens = { calls += it.id }, setZoom = { calls += it })
        compose.mainClock.autoAdvance = false
        show("live", Setup(), live(), actions)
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
