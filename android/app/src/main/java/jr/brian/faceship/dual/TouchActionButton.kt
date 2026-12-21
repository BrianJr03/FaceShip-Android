package jr.brian.faceship.dual

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.fsFill
import jr.brian.faceship.ui.components.glassFill
import jr.brian.faceship.ui.components.goldFill
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * A large touch target for the bottom screen. Never takes focus: the gamepad belongs to the top
 * screen. [primary] (gold) is for Play. [compact] is for a row of actions beside a panel, such as
 * the deck's Import and Play.
 */
@Composable
fun TouchActionButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    primary: Boolean = false,
    compact: Boolean = false,
) {
    val colors = FsTheme.colors
    val shape = FsTheme.shapes.large
    val fill = if (primary && enabled) goldFill() else glassFill(focused = false)
    val content = when {
        !enabled -> colors.textTertiary
        primary -> colors.onAccent
        else -> colors.textPrimary
    }
    Box(
        modifier = modifier
            .defaultMinSize(minHeight = if (compact) FsTheme.focus.touchActionHeight else FsTheme.focus.minTarget * 2)
            .fsFill(fill, shape)
            .focusProperties { canFocus = false }
            .clickable(enabled = enabled, role = Role.Button, indication = ripple(), interactionSource = null, onClick = onClick)
            .padding(FsTheme.spacing.lg),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            style = if (primary && !compact) FsTheme.typography.display else FsTheme.typography.title,
            color = content,
            textAlign = TextAlign.Center,
        )
    }
}

@FsPreviews
@Composable
private fun TouchActionButtonPreview() {
    FsTheme {
        Column(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
        ) {
            TouchActionButton(stringResource(R.string.home_play), onClick = {}, primary = true, modifier = Modifier.fillMaxWidth())
            TouchActionButton(stringResource(R.string.home_play), onClick = {}, primary = true, enabled = false, modifier = Modifier.fillMaxWidth())
            TouchActionButton(stringResource(R.string.mods_import), onClick = {}, modifier = Modifier.fillMaxWidth())
            TouchActionButton(stringResource(R.string.home_play), onClick = {}, primary = true, compact = true, modifier = Modifier.fillMaxWidth())
            TouchActionButton(stringResource(R.string.mods_import), onClick = {}, compact = true, modifier = Modifier.fillMaxWidth())
        }
    }
}
