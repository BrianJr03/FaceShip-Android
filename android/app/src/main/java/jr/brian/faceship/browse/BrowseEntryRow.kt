package jr.brian.faceship.browse

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** Home's way into GameBanana, shaped like its Import row. */
@Composable
fun BrowseEntryRow(onBrowse: () -> Unit, modifier: Modifier = Modifier) {
    FsCard(modifier = modifier) {
        FsFocusRow(onClick = onBrowse) {
            FsRowText(
                title = stringResource(R.string.browse_open),
                description = stringResource(R.string.browse_open_hint),
            )
        }
    }
}

@FsPreviews
@Composable
private fun BrowseEntryRowPreview() {
    FsTheme {
        Box(Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            BrowseEntryRow(onBrowse = {})
        }
    }
}
