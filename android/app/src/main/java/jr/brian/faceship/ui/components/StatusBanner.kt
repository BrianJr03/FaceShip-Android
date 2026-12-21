package jr.brian.faceship.ui.components

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.ui.theme.FsColors
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import jr.brian.faceship.ui.theme.toneContainer

enum class StatusTone(@param:StringRes val labelRes: Int) {
    Info(R.string.status_info),
    Warning(R.string.status_warning),
    Error(R.string.status_error),
}

private fun FsColors.color(tone: StatusTone): Color = when (tone) {
    StatusTone.Info -> accent
    StatusTone.Warning -> warning
    StatusTone.Error -> danger
}

/**
 * An inline status message. The tone shows as a colored bar and a named label, so it never relies
 * on color alone. [action] (for example a secondary [FsButton] to retry) sits under the text.
 */
@Composable
fun StatusBanner(
    tone: StatusTone,
    message: String,
    modifier: Modifier = Modifier,
    title: String? = null,
    action: (@Composable () -> Unit)? = null,
) {
    val colors = FsTheme.colors
    val spacing = FsTheme.spacing
    val toneColor = colors.color(tone)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(IntrinsicSize.Min)
            .clip(FsTheme.shapes.medium)
            .background(colors.toneContainer(toneColor))
            .semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        Box(
            modifier = Modifier
                .width(spacing.xs)
                .fillMaxHeight()
                .background(toneColor),
        )
        Column(
            modifier = Modifier.padding(spacing.lg),
            verticalArrangement = Arrangement.spacedBy(spacing.xs),
        ) {
            Text(
                text = stringResource(tone.labelRes),
                style = FsTheme.typography.label,
                color = toneColor,
            )
            if (title != null) {
                Text(text = title, style = FsTheme.typography.body, color = colors.textPrimary)
            }
            Text(text = message, style = FsTheme.typography.body, color = colors.textSecondary)
            if (action != null) {
                Box(modifier = Modifier.padding(top = spacing.sm), contentAlignment = Alignment.CenterStart) {
                    action()
                }
            }
        }
    }
}

@FsPreviews
@Composable
private fun StatusBannerPreview() {
    FsTheme {
        Column(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        ) {
            StatusBanner(tone = StatusTone.Info, message = stringResource(R.string.preview_banner_info))
            StatusBanner(tone = StatusTone.Warning, message = stringResource(R.string.preview_banner_warning))
            StatusBanner(
                tone = StatusTone.Error,
                title = stringResource(R.string.preview_banner_error_title),
                message = stringResource(R.string.preview_banner_error),
                action = {
                    FsButton(
                        text = stringResource(R.string.preview_banner_retry),
                        onClick = {},
                        style = FsButtonStyle.Secondary,
                    )
                },
            )
        }
    }
}
