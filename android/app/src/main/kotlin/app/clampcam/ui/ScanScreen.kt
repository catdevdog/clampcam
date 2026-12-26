package app.clampcam.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.AndroidExternalSurface
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.clampcam.R

/** PC 화면의 QR 코드를 카메라로 읽음. 안내와 버튼이 먼저 자리를 잡고, 카메라 화면은 남은 곳에 맞춤. */
@Composable
fun ScanScreen(scan: Scan, wide: Boolean, actions: AppActions) {
    BackHandler(onBack = actions.cancelScan)
    val ratio = scan.size.width.toFloat() / scan.size.height
    if (wide) {
        Row(Modifier.fillMaxSize().safeDrawingPadding()) {
            Box(Modifier.weight(1f).fillMaxHeight(), Alignment.Center) { Preview(scan, ratio, actions) }
            Column(Modifier.width(260.dp).fillMaxHeight().padding(20.dp)) {
                Guide(scan, Modifier.weight(1f).verticalScroll(rememberScrollState()))
                Button(stringResource(R.string.cancel), Dark, Modifier.fillMaxWidth(), false, actions.cancelScan)
            }
        }
    } else {
        Column(Modifier.fillMaxSize().safeDrawingPadding()) {
            Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) { Preview(scan, 1 / ratio, actions) }
            Column(Modifier.padding(20.dp), Arrangement.spacedBy(20.dp)) {
                Guide(scan)
                Button(stringResource(R.string.cancel), Dark, Modifier.fillMaxWidth(), false, actions.cancelScan)
            }
        }
    }
}

@Composable
private fun Guide(scan: Scan, modifier: Modifier = Modifier) = Column(modifier, Arrangement.spacedBy(6.dp)) {
    Label(stringResource(R.string.scan_title), Dark.text, size = 22.sp, bold = true)
    val help = when (scan.problem) {
        null -> R.string.scan_help
        Scan.Problem.OTHER_CODE -> R.string.scan_other_code
        Scan.Problem.CAMERA -> R.string.scan_camera
    }
    Label(stringResource(help), Dark.quiet, Modifier.semantics { liveRegion = LiveRegionMode.Polite })
}

@Composable
private fun Preview(scan: Scan, ratio: Float, actions: AppActions) {
    val description = stringResource(R.string.preview)
    val box = Modifier.aspectRatio(ratio).semantics { contentDescription = description }
    // 미리보기 도구와 화면 시험에는 카메라가 없음.
    if (LocalInspectionMode.current) return Box(box.background(Dark.line))
    // Android 10은 자르지 않으면 카메라 자리를 비울 때 화면 전체를 지움.
    AndroidExternalSurface(box.clipToBounds(), surfaceSize = IntSize(scan.size.width, scan.size.height)) {
        onSurface { surface, _, _ ->
            actions.scanPreview(surface)
            surface.onDestroyed { actions.scanPreview(null) }
        }
    }
}
