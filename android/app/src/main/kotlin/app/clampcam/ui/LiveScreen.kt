package app.clampcam.ui

import android.os.SystemClock
import android.util.Size
import android.view.accessibility.AccessibilityManager
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.AndroidExternalSurface
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.clampcam.LinkState
import app.clampcam.R
import app.clampcam.link.Lens
import java.util.Locale
import kotlin.math.abs
import kotlinx.coroutines.delay

private const val DIM_AFTER_MS = 10_000

@Composable
fun LiveScreen(link: LinkState, wide: Boolean, actions: AppActions) {
    var touches by remember { mutableIntStateOf(0) }
    var dim by remember { mutableStateOf(false) }
    val accessibility = LocalContext.current.getSystemService(AccessibilityManager::class.java)

    LaunchedEffect(touches) {
        // 화면 읽기 등을 쓰면 시스템 설정에 맞춰 더 오래 기다림.
        val wait = accessibility.getRecommendedTimeoutMillis(DIM_AFTER_MS, AccessibilityManager.FLAG_CONTENT_CONTROLS)
        delay(wait.toLong())
        dim = true
    }
    DisposableEffect(dim) {
        actions.dim(dim)
        onDispose { actions.dim(false) }
    }

    val seconds = secondsSince(link.liveSince)
    if (dim) {
        val wake: () -> Unit = {
            dim = false
            touches++
        }
        BackHandler(onBack = wake)
        DimScreen(link.pc.orEmpty(), seconds, wake)
        return
    }
    val watchTouches = Modifier.pointerInput(Unit) {
        awaitPointerEventScope {
            while (true) {
                awaitPointerEvent(PointerEventPass.Initial)
                touches++
            }
        }
    }
    if (wide) {
        Row(Modifier.fillMaxSize().then(watchTouches)) {
            Box(Modifier.weight(1f).fillMaxHeight().background(Color.Black), Alignment.Center) { Preview(actions) }
            Column(Modifier.width(304.dp).fillMaxHeight()) {
                Status(link, seconds, WindowInsetsSides.Top + WindowInsetsSides.End)
                Column(
                    Modifier
                        .weight(1f)
                        .verticalScroll(rememberScrollState())
                        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.End))
                        .padding(20.dp),
                ) { Controls(link, actions, upright = false) }
            }
        }
    } else {
        Column(Modifier.fillMaxSize().then(watchTouches)) {
            Status(link, seconds, WindowInsetsSides.Top + WindowInsetsSides.Horizontal)
            Box(Modifier.weight(1f).fillMaxWidth().background(Color.Black), Alignment.Center) { Preview(actions) }
            Column(
                Modifier
                    .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal))
                    .padding(20.dp),
            ) { Controls(link, actions, upright = true) }
        }
    }
}

@Composable
private fun Status(link: LinkState, seconds: Long, insets: WindowInsetsSides) = Column(
    Modifier
        .fillMaxWidth()
        .background(LiveRed)
        .windowInsetsPadding(WindowInsets.safeDrawing.only(insets))
        .padding(horizontal = 20.dp, vertical = 14.dp),
) {
    Label(stringResource(R.string.live, clock(seconds)), Color.White, size = 22.sp, bold = true)
    Label(stringResource(R.string.live_to, link.pc.orEmpty()), Color.White)
}

/** PC로 가는 영상과 같은 범위. */
@Composable
private fun Preview(actions: AppActions) {
    val description = stringResource(R.string.preview)
    val box = Modifier.aspectRatio(16f / 9f).semantics { contentDescription = description }
    // 미리보기 도구와 화면 시험에는 카메라가 없음.
    if (LocalInspectionMode.current) return Box(box.background(Dark.line))
    AndroidExternalSurface(box) {
        onSurface { surface, width, height ->
            actions.preview(surface, Size(width, height))
            surface.onChanged { w, h -> actions.preview(surface, Size(w, h)) }
            surface.onDestroyed { actions.preview(null, Size(1, 1)) }
        }
    }
}

@Composable
private fun ColumnScope.Controls(link: LinkState, actions: AppActions, upright: Boolean) {
    val lens = link.lenses.find { it.id == link.camera?.lens }
    val other = link.lenses.find { it.id != link.camera?.lens }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (lens != null) ZoomChoice(zoomSteps(lens), link.camera?.zoom ?: 1f, actions.setZoom)
        if (other != null) {
            val name = if (other.facing == "front") R.string.live_front else R.string.live_back
            Button(stringResource(name), Dark, Modifier.fillMaxWidth(), primary = false) { actions.switchLens(other) }
        }
        Button(stringResource(R.string.live_stop), Dark, Modifier.fillMaxWidth(), onClick = actions.stop)
        if (upright) Label(stringResource(R.string.live_upright), Dark.text, size = 15.sp)
        Label(stringResource(R.string.live_dims), Dark.quiet, size = 15.sp)
    }
}

@Composable
private fun ZoomChoice(steps: List<Float>, current: Float, onChange: (Float) -> Unit) = Row(
    Modifier.fillMaxWidth().clip(Corner).border(1.dp, Dark.line, Corner),
) {
    for (zoom in steps) {
        val on = abs(zoom - current) < 0.05f
        val text = String.format(Locale.ROOT, if (zoom % 1f == 0f) "%.0f×" else "%.1f×", zoom)
        val description = stringResource(R.string.zoom, text)
        Box(
            Modifier
                .weight(1f)
                .heightIn(min = 52.dp)
                .background(if (on) Dark.fill else Color.Transparent)
                .selectable(on, role = Role.RadioButton) { onChange(zoom) }
                .semantics { contentDescription = description },
            Alignment.Center,
        ) { Label(text, if (on) Dark.onFill else Dark.text, bold = true) }
    }
}

/** 렌즈가 지원하는 배율 중 자주 쓰는 값. */
fun zoomSteps(lens: Lens): List<Float> =
    listOfNotNull(lens.zoomMin.takeIf { it < 0.95f }) + listOf(1f, 2f, 5f).filter { it <= lens.zoomMax }

@Composable
private fun DimScreen(pc: String, seconds: Long, onWake: () -> Unit) = Column(
    Modifier
        .fillMaxSize()
        .background(Color.Black)
        .clickable(interactionSource = null, indication = null, onClick = onWake)
        .safeDrawingPadding()
        .padding(28.dp)
        // OLED에 같은 글자가 남지 않도록 1분마다 조금씩 옮김.
        .offset(x = (seconds / 60 % 5 * 6).toInt().dp, y = (seconds / 60 % 7 * 6).toInt().dp),
    verticalArrangement = Arrangement.SpaceBetween,
) {
    Column {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.size(16.dp).background(LiveRedOnBlack, CircleShape))
            Label(stringResource(R.string.dim_live), LiveRedOnBlack, size = 22.sp, bold = true)
        }
        Label(clock(seconds), Color(0xFFD6D6D3), size = 72.sp)
        Label(stringResource(R.string.live_to, pc), Color(0xFFB4B4B0))
    }
    Label(stringResource(R.string.dim_wake), Color(0xFFD6D6D3), Modifier.padding(bottom = 40.dp), align = TextAlign.Start)
}

@Composable
private fun secondsSince(start: Long): Long {
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(start) {
        while (true) {
            now = SystemClock.elapsedRealtime()
            delay(1000 - (now - start).coerceAtLeast(0) % 1000)
        }
    }
    return ((now - start) / 1000).coerceAtLeast(0)
}

private fun clock(seconds: Long): String {
    val (h, m, s) = Triple(seconds / 3600, seconds / 60 % 60, seconds % 60)
    return if (h > 0) String.format(Locale.ROOT, "%d:%02d:%02d", h, m, s) else String.format(Locale.ROOT, "%02d:%02d", m, s)
}
