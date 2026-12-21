package jr.brian.faceship.home

import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import jr.brian.faceship.R
import jr.brian.faceship.safemode.CrashReport
import jr.brian.faceship.safemode.ReportView
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.failureReasonText
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.system.DialogSystemBarsHidden
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.launch

private const val CRASHES_DIR = "files/sb4-recomp/crashes"

/** How much of the visible text one D-pad press scrolls, so a line or two stays in view. */
private const val SCROLL_STEP = 0.75f

/** The crash report over the whole screen; Back or Close closes it. */
@Composable
fun CrashReportDialog(report: ReportView, onClose: () -> Unit) {
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        DialogSystemBarsHidden()
        CrashReportContent(
            report = report,
            onClose = onClose,
            modifier = Modifier.padding(FsTheme.spacing.xl),
        )
    }
}

/** The report's text, which takes focus and scrolls with the D-pad; Close sits under it. */
@Composable
fun CrashReportContent(report: ReportView, onClose: () -> Unit, modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    val spacing = FsTheme.spacing
    val name = when (report) {
        is ReportView.Shown -> report.report.name
        is ReportView.Failed -> report.name
    }
    Column(
        modifier = modifier
            .fillMaxSize()
            .clip(FsTheme.shapes.large)
            .background(colors.surface)
            .padding(spacing.xl),
        verticalArrangement = Arrangement.spacedBy(spacing.md),
    ) {
        Text(text = stringResource(R.string.crash_report_title), style = FsTheme.typography.title, color = colors.textPrimary)
        Text(
            text = stringResource(R.string.crash_report_saved_as, appFolder("$CRASHES_DIR/$name")),
            style = FsTheme.typography.label,
            color = colors.textSecondary,
        )
        ScrollingReportText(
            text = when (report) {
                is ReportView.Shown -> report.report.text
                is ReportView.Failed -> stringResource(R.string.crash_report_failed, failureReasonText(report.reason))
            },
            modifier = Modifier.weight(1f),
        )
        if (report is ReportView.Shown && report.report.cut) {
            Text(text = stringResource(R.string.crash_report_cut), style = FsTheme.typography.label, color = colors.textSecondary)
        }
        FsButton(
            text = stringResource(R.string.crash_report_close),
            onClick = onClose,
            style = FsButtonStyle.Secondary,
        )
    }
}

/**
 * Text in a focusable scrolling box: D-pad up and down scroll it while there is more that way,
 * then move focus on as usual.
 */
@Composable
internal fun ScrollingReportText(text: String, modifier: Modifier = Modifier) {
    val scroll = rememberScrollState()
    val scope = rememberCoroutineScope()
    val motion = FsTheme.motion
    val shape = FsTheme.shapes.medium
    val source = remember { MutableInteractionSource() }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    Box(
        modifier = modifier
            .fillMaxWidth()
            .fsFocusIndication(source, shape, scale = 1f)
            .clip(shape)
            .background(FsTheme.colors.background)
            .focusRequester(focus)
            .onKeyEvent { event ->
                if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
                val step = scroll.viewportSize * SCROLL_STEP
                val by = when {
                    event.key == Key.DirectionDown && scroll.canScrollForward -> step
                    event.key == Key.DirectionUp && scroll.canScrollBackward -> -step
                    else -> return@onKeyEvent false
                }
                scope.launch { scroll.animateScrollBy(by, motion.focus()) }
                true
            }
            .focusable(interactionSource = source)
            .verticalScroll(scroll)
            .padding(FsTheme.spacing.lg),
    ) {
        Text(
            text = text,
            style = FsTheme.typography.body.copy(fontFamily = FontFamily.Monospace),
            color = FsTheme.colors.textPrimary,
        )
    }
}

@FsPreviews
@Composable
private fun CrashReportContentPreview() {
    FsTheme {
        CrashReportContent(
            report = ReportView.Shown(
                CrashReport(name = PREVIEW_REPORT, text = stringResource(R.string.preview_crash_report), cut = true),
            ),
            onClose = {},
            modifier = Modifier.background(FsTheme.colors.background),
        )
    }
}

internal const val PREVIEW_REPORT = "crash-20261214-101500.txt"
