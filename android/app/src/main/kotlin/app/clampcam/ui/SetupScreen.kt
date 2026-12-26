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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.clampcam.R
import app.clampcam.link.StopReason

private class Step(val title: Int, val done: Boolean, val help: Int, val action: Int? = null, val onAction: () -> Unit = {})

/** 할 일을 순서대로 보여 주고, 지금 할 일 하나만 자세히 안내. */
@Composable
fun SetupScreen(setup: Setup, wide: Boolean, colors: Palette, actions: AppActions) {
    val steps = listOf(
        if (setup.cameraBlocked) {
            Step(
                R.string.step_permission, setup.camera, R.string.step_permission_blocked_help,
                R.string.step_permission_blocked_action, actions.openAppSettings,
            )
        } else {
            Step(
                R.string.step_permission, setup.camera, R.string.step_permission_help,
                R.string.step_permission_action, actions.allowCamera,
            )
        },
        if (setup.developer) {
            Step(
                R.string.step_debugging, setup.debugging, R.string.step_debugging_help,
                R.string.step_debugging_action, actions.openDeveloperOptions,
            )
        } else {
            Step(
                R.string.step_debugging, setup.debugging, R.string.step_developer_help,
                R.string.step_developer_action, actions.openAboutPhone,
            )
        },
        Step(R.string.step_cable, setup.cable, R.string.step_cable_help),
        Step(R.string.step_pc, false, R.string.step_pc_help),
    )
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
            Spacer(Modifier.height(if (wide) 16.dp else 28.dp))
            steps.forEachIndexed { i, step -> StepRow(step, i == current, colors) }
            Line(colors)
        }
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
            Label(stringResource(step.help), colors.quiet, Modifier.padding(top = 6.dp))
            step.action?.let {
                Button(stringResource(it), colors, Modifier.padding(top = 16.dp).fillMaxWidth(), onClick = step.onAction)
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
