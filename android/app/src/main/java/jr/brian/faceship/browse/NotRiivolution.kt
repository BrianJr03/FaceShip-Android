package jr.brian.faceship.browse

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.deck.ControlDeck
import jr.brian.faceship.deck.DeckForm
import jr.brian.faceship.deck.DeckTab
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.mods.GbArchiveFormat
import jr.brian.faceship.mods.GbFileContents
import jr.brian.faceship.mods.GbModDetails
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsRailPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** The deck's Install card when GameBanana's file list shows [modName] is no Riivolution mod. */
@Composable
fun NotRiivolutionNotice(modName: String, modifier: Modifier = Modifier) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        Text(text = modName, style = FsTheme.typography.title, color = FsTheme.colors.textPrimary)
        NotRiivolutionText()
    }
}

/** Why a file can't be installed here, in a file row or the deck's card. */
@Composable
fun NotRiivolutionText(modifier: Modifier = Modifier) {
    Text(
        text = stringResource(R.string.discover_not_riivolution),
        style = FsTheme.typography.body,
        color = FsTheme.colors.warning,
        modifier = modifier,
    )
}

@Composable
private fun notRiivolutionState(): ModDetailsUiState {
    val mod = previewMod(
        id = 3,
        name = stringResource(R.string.preview_mod_name_2),
        author = stringResource(R.string.preview_gb_author),
        category = stringResource(R.string.preview_gb_category),
    )
    val file = previewFile(3, stringResource(R.string.preview_gb_file_zip), GbArchiveFormat.ZIP)
    val details = GbModDetails(
        id = mod.id,
        name = mod.name,
        author = mod.author,
        category = mod.category,
        version = "",
        summary = "",
        description = "",
        downloads = 0,
        likes = 0,
        views = 0,
        updatedEpochSeconds = 0,
        screenshots = emptyList(),
        files = listOf(file),
        elsewhere = emptyList(),
        pageUrl = "",
    )
    return ModDetailsUiState(
        focused = mod,
        focusedDetails = details,
        contents = mapOf(file.id to GbFileContents.NotRiivolution),
    )
}

@FsPreviews
@Composable
private fun NotRiivolutionNoticePreview() {
    FsTheme {
        FsCard(modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            NotRiivolutionNotice(modName = stringResource(R.string.preview_mod_name_2))
        }
    }
}

@FsPreviews
@Composable
private fun DiscoverDeckNotRiivolutionPreview() {
    FsTheme {
        DiscoverDeck(
            browse = BrowseUiState(status = BrowseStatus.Ready),
            details = notRiivolutionState(),
            onBrowseIntent = {},
            onDetailsIntent = {},
            onReady = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

/** The rail: the card has no button, so the card itself takes gamepad focus. */
@FsRailPreviews
@Composable
private fun DiscoverRailNotRiivolutionPreview() {
    FsTheme {
        val details = notRiivolutionState()
        ControlDeck(
            tab = DeckTab.Discover,
            mods = ModsUiState(loading = false),
            onSelectTab = {},
            onModsIntent = {},
            form = DeckForm.Rail,
            discover = { modifier ->
                DiscoverDeck(
                    browse = BrowseUiState(status = BrowseStatus.Ready),
                    details = details,
                    onBrowseIntent = {},
                    onDetailsIntent = {},
                    onReady = {},
                    rail = true,
                    modifier = modifier,
                )
            },
        )
    }
}
