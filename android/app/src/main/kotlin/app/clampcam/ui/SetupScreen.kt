package app.clampcam.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.clampcam.R
import app.clampcam.WifiState
import app.clampcam.link.Route
import app.clampcam.link.StopReason

private class Step(
    val title: Int,
    val done: Boolean,
    val help: String,
    val action: Int? = null,
    val primary: Boolean = true,
    val onAction: () -> Unit = {},
)

/** 할 일을 순서대로 보여 주고, 지금 할 일 하나만 자세히 안내. */
@Composable
fun SetupScreen(setup: Setup, wifi: WifiState, wide: Boolean, colors: Palette, actions: AppActions) {
    // 둘 다 항상 연결을 받으므로, 여기서는 안내만 바뀜. 이미 케이블로 쓰던 사람에게는 케이블 안내를 먼저 보여 줌.
    var chosen by rememberSaveable { mutableStateOf<Route?>(null) }
    val cable = setup.debugging && setup.cable && wifi.pcs.isEmpty() && !wifi.waiting
    val route = chosen ?: if (cable) Route.USB else Route.WIFI
    val steps = listOf(permissionStep(setup, actions)) +
        if (route == Route.WIFI) wifiSteps(wifi, actions) else cableSteps(setup, actions)
    val current = steps.indexOfFirst { !it.done }

    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .safeDrawingPadding()
            .padding(horizontal = 20.dp, vertical = if (wide) 16.dp else 28.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Column(Modifier.widthIn(max = 560.dp).fillMaxWidth()) {
            Title(stringResource(R.string.connect_title), colors)
            Spacer(Modifier.height(if (wide) 12.dp else 20.dp))
            Choice(
                Route.entries.reversed(),
                selected = { it == route },
                colors = colors,
                text = { stringResource(if (it == Route.WIFI) R.string.route_wifi else R.string.route_usb) },
                onChange = { chosen = it },
            )
            Spacer(Modifier.height(if (wide) 12.dp else 20.dp))
            steps.forEachIndexed { i, step -> StepRow(step, i == current, colors) }
            Line(colors)
            if (route == Route.WIFI && setup.camera && wifi.pcs.isNotEmpty()) PairedPcs(wifi, colors, actions)
        }
    }
}

@Composable
private fun permissionStep(setup: Setup, actions: AppActions) = if (setup.cameraBlocked) {
    Step(
        R.string.step_permission, setup.camera, stringResource(R.string.step_permission_blocked_help),
        R.string.step_permission_blocked_action, onAction = actions.openAppSettings,
    )
} else {
    Step(
        R.string.step_permission, setup.camera, stringResource(R.string.step_permission_help),
        R.string.step_permission_action, onAction = actions.allowCamera,
    )
}

@Composable
private fun wifiSteps(wifi: WifiState, actions: AppActions) = listOf(
    Step(
        R.string.step_wifi, wifi.address != null, stringResource(R.string.step_wifi_help),
        R.string.step_wifi_action, onAction = actions.openWifiSettings,
    ),
    if (wifi.waiting) {
        Step(
            R.string.step_pair, false, stringResource(R.string.step_pair_waiting_help, wifi.address.orEmpty()),
            R.string.cancel, primary = false, onAction = actions.cancelPairing,
        )
    } else {
        Step(
            R.string.step_pair, wifi.pcs.isNotEmpty(), stringResource(R.string.step_pair_help),
            R.string.step_pair_action, onAction = actions.scan,
        )
    },
    Step(R.string.step_pc, false, stringResource(R.string.step_pc_wifi_help)),
)

@Composable
private fun cableSteps(setup: Setup, actions: AppActions) = listOf(
    if (setup.developer) {
        Step(
            R.string.step_debugging, setup.debugging, stringResource(R.string.step_debugging_help),
            R.string.step_debugging_action, onAction = actions.openDeveloperOptions,
        )
    } else {
        Step(
            R.string.step_debugging, setup.debugging, stringResource(R.string.step_developer_help),
            R.string.step_developer_action, onAction = actions.openAboutPhone,
        )
    },
    Step(R.string.step_cable, setup.cable, stringResource(R.string.step_cable_help)),
    Step(R.string.step_pc, false, stringResource(R.string.step_pc_help)),
)

@Composable
private fun PairedPcs(wifi: WifiState, colors: Palette, actions: AppActions) = Column(Modifier.padding(top = 28.dp)) {
    Label(stringResource(R.string.pcs_title), colors.text, Modifier.semantics { heading() }, bold = true)
    for (pc in wifi.pcs) {
        Row(
            Modifier.fillMaxWidth().padding(top = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Label(pc.name, colors.text, Modifier.weight(1f))
            val description = stringResource(R.string.pcs_remove_description, pc.name)
            Button(
                stringResource(R.string.pcs_remove), colors,
                Modifier.semantics { contentDescription = description }, primary = false,
            ) { actions.forget(pc) }
        }
    }
    if (!wifi.waiting) {
        Button(
            stringResource(R.string.pcs_add), colors, Modifier.padding(top = 12.dp).fillMaxWidth(),
            primary = false, onClick = actions.scan,
        )
    }
}

@Composable
private fun StepRow(step: Step, current: Boolean, colors: Palette) {
    Line(colors)
    Column(Modifier.fillMaxWidth().padding(vertical = 18.dp)) {
        Row(
            Modifier.fillMaxWidth().semantics(mergeDescendants = true) {},
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Label(
                stringResource(step.title),
                if (current) colors.text else colors.quiet,
                Modifier.weight(1f).alignByBaseline(),
                size = if (current) 22.sp else 17.sp,
                bold = current,
            )
            val status = when {
                step.done -> R.string.step_done
                current -> R.string.step_now
                else -> R.string.step_todo
            }
            Label(
                stringResource(status),
                if (current) colors.text else colors.quiet,
                Modifier.alignByBaseline(),
                size = 15.sp,
                bold = current,
            )
        }
        if (current) {
            Label(step.help, colors.quiet, Modifier.padding(top = 6.dp))
            step.action?.let {
                Button(
                    stringResource(it), colors, Modifier.padding(top = 16.dp).fillMaxWidth(), step.primary, step.onAction,
                )
            }
        }
    }
}

@Composable
private fun Line(colors: Palette) = Box(Modifier.fillMaxWidth().height(1.dp).background(colors.line))

@Composable
private fun Title(text: String, colors: Palette) =
    Label(text, colors.text, Modifier.semantics { heading() }, size = 32.sp, bold = true)

@Composable
fun ConnectedScreen(pc: String, reason: String?, colors: Palette) = Column(
    Modifier.fillMaxSize().safeDrawingPadding().padding(20.dp),
    verticalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterVertically),
) {
    val body = when (reason) {
        StopReason.CAMERA_IN_USE -> R.string.connected_in_use
        StopReason.CAMERA_ERROR, StopReason.PERMISSION -> R.string.connected_error
        StopReason.STOPPED_ON_PHONE -> R.string.connected_stopped
        else -> R.string.connected_body
    }
    Title(stringResource(R.string.connected_title, pc), colors)
    Label(stringResource(body), colors.quiet, Modifier.widthIn(max = 560.dp))
}
