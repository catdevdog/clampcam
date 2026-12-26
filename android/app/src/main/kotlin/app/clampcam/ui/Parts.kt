package app.clampcam.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.clampcam.R

/** 무채색과 송출 중 빨강 하나만 사용. */
class Palette(val back: Color, val text: Color, val quiet: Color, val line: Color, val fill: Color, val onFill: Color)

private val Light = Palette(
    back = Color(0xFFF3F3F2),
    text = Color(0xFF161616),
    quiet = Color(0xFF5C5C5A),
    line = Color(0xFFBDBDB9),
    fill = Color(0xFF161616),
    onFill = Color.White,
)

/** 어두운 화면 모드와, 항상 어두운 송출 화면. */
val Dark = Palette(
    back = Color(0xFF161616),
    text = Color.White,
    quiet = Color(0xFFCFCFCB),
    line = Color(0xFF8A8A86),
    fill = Color.White,
    onFill = Color(0xFF161616),
)

val LiveRed = Color(0xFFC9281C)
val LiveRedOnBlack = Color(0xFFFF6A5C)
val Corner = RoundedCornerShape(6.dp)

private val Sans = FontFamily(
    Font(R.font.clampcam_regular, FontWeight.Normal),
    Font(R.font.clampcam_semibold, FontWeight.SemiBold),
)

@Composable
fun palette() = if (isSystemInDarkTheme()) Dark else Light

@Composable
fun Label(
    text: String,
    color: Color,
    modifier: Modifier = Modifier,
    size: TextUnit = 17.sp,
    bold: Boolean = false,
    align: TextAlign = TextAlign.Start,
) = BasicText(
    text,
    modifier,
    style = TextStyle(
        color = color,
        fontSize = size,
        lineHeight = size * if (size.value >= 28) 1.2f else 1.45f,
        fontFamily = Sans,
        fontWeight = if (bold) FontWeight.SemiBold else FontWeight.Normal,
        fontFeatureSettings = "tnum",
        textAlign = align,
        lineBreak = if (bold) LineBreak.Heading else LineBreak.Paragraph,
    ),
)

/** 여러 개 중 하나를 고르는 줄. */
@Composable
fun <T> Choice(
    options: List<T>,
    selected: (T) -> Boolean,
    colors: Palette,
    text: @Composable (T) -> String,
    description: @Composable (T) -> String? = { null },
    onChange: (T) -> Unit,
) = Row(Modifier.fillMaxWidth().clip(Corner).border(1.dp, colors.line, Corner)) {
    for (option in options) {
        val on = selected(option)
        val spoken = description(option)
        Box(
            Modifier
                .weight(1f)
                .heightIn(min = 52.dp)
                .background(if (on) colors.fill else Color.Transparent)
                .selectable(on, role = Role.RadioButton) { onChange(option) }
                .semantics { spoken?.let { contentDescription = it } },
            Alignment.Center,
        ) { Label(text(option), if (on) colors.onFill else colors.text, bold = true) }
    }
}

@Composable
fun Button(
    text: String,
    colors: Palette,
    modifier: Modifier = Modifier,
    primary: Boolean = true,
    onClick: () -> Unit,
) = Box(
    modifier
        .heightIn(min = 52.dp)
        .clip(Corner)
        .then(if (primary) Modifier.background(colors.fill) else Modifier.border(BorderStroke(1.dp, colors.line), Corner))
        .clickable(role = Role.Button, onClick = onClick)
        .padding(horizontal = 18.dp, vertical = 12.dp),
    contentAlignment = Alignment.Center,
) {
    Label(text, if (primary) colors.onFill else colors.text, bold = true, align = TextAlign.Center)
}
