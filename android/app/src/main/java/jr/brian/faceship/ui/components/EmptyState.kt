package jr.brian.faceship.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import jr.brian.faceship.R
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * Nothing to show yet: what is missing ([title]), how to fix it ([message]) and, when there is
 * one, the next step as [action] (usually a primary [FsButton], which should take focus). A small
 * [PlanetMark] sits above unless [showMark] is off.
 */
@Composable
fun EmptyState(
    title: String,
    message: String,
    modifier: Modifier = Modifier,
    showMark: Boolean = true,
    action: (@Composable () -> Unit)? = null,
) {
    Column(
        modifier = modifier.padding(FsTheme.spacing.xl),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        if (showMark) {
            PlanetMark(modifier = Modifier.size(FsTheme.sky.planetSmall))
        }
        Text(
            text = title,
            style = FsTheme.typography.title,
            color = FsTheme.colors.textPrimary,
            textAlign = TextAlign.Center,
        )
        Text(
            text = message,
            style = FsTheme.typography.body,
            color = FsTheme.colors.textSecondary,
            textAlign = TextAlign.Center,
        )
        if (action != null) {
            Spacer(Modifier.height(FsTheme.spacing.lg))
            action()
        }
    }
}

@FsPreviews
@Composable
private fun EmptyStatePreview() {
    FsTheme {
        EmptyState(
            title = stringResource(R.string.preview_empty_title),
            message = stringResource(R.string.preview_empty_message),
            modifier = Modifier.background(FsTheme.colors.background),
            action = { FsButton(text = stringResource(R.string.preview_empty_action), onClick = {}) },
        )
    }
}
