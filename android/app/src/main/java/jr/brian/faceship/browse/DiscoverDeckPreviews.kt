package jr.brian.faceship.browse

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.deck.ControlDeck
import jr.brian.faceship.deck.DeckForm
import jr.brian.faceship.deck.DeckTab
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.mods.GbArchiveFormat
import jr.brian.faceship.mods.GbCategory
import jr.brian.faceship.mods.GbFile
import jr.brian.faceship.mods.GbFileBlocker
import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.mods.GbModDetails
import jr.brian.faceship.mods.GbSort
import jr.brian.faceship.ui.theme.FsDeckPreviews
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsRailPreviews
import jr.brian.faceship.ui.theme.FsTheme

private fun previewDetails(mod: GbMod, file: GbFile) = GbModDetails(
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

@FsPreviews
@Composable
private fun DiscoverDeckInstallPreview() {
    FsTheme {
        val mod = previewMod(
            id = 1,
            name = stringResource(R.string.preview_mod_name),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val file = previewFile(1, stringResource(R.string.preview_gb_file_zip), GbArchiveFormat.ZIP)
        DiscoverDeck(
            browse = BrowseUiState(status = BrowseStatus.Ready),
            details = ModDetailsUiState(
                focused = mod,
                focusedDetails = previewDetails(mod, file),
                install = InstallStatus.Downloading(file.id, 1_500_000, file.sizeBytes),
                installTarget = InstallTarget(mod.id, mod.name, file.name),
            ),
            onBrowseIntent = {},
            onDetailsIntent = {},
            onReady = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun DiscoverDeckBlockedPreview() {
    FsTheme {
        val mod = previewMod(
            id = 2,
            name = stringResource(R.string.preview_mod_name_2),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val file = previewFile(2, stringResource(R.string.preview_gb_file_archived), GbArchiveFormat.ZIP, GbFileBlocker.ARCHIVED)
        DiscoverDeck(
            browse = BrowseUiState(
                sort = GbSort.Newest,
                status = BrowseStatus.Ready,
                categories = listOf(
                    GbCategory(1, stringResource(R.string.preview_gb_category_files), 25),
                    GbCategory(2, stringResource(R.string.preview_gb_category_maps), 18),
                    GbCategory(3, stringResource(R.string.preview_gb_category_skins), 6),
                ),
                categoryId = 2,
            ),
            details = ModDetailsUiState(focused = mod, focusedDetails = previewDetails(mod, file)),
            onBrowseIntent = {},
            onDetailsIntent = {},
            onReady = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun DiscoverDeckReadyPreview() {
    FsTheme {
        val name = stringResource(R.string.preview_mod_name)
        DiscoverDeck(
            browse = BrowseUiState(status = BrowseStatus.Ready),
            details = ModDetailsUiState(
                install = InstallStatus.Installed(1, listOf(name)),
                installTarget = InstallTarget(1, name, name),
                readyToPlay = true,
            ),
            onBrowseIntent = {},
            onDetailsIntent = {},
            onReady = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

/** The Thor's deck: search, both sort chips, the categories and Install all show at once. */
@FsDeckPreviews
@Composable
private fun DiscoverDeckOnThorPreview() {
    FsTheme {
        val mod = previewMod(
            id = 1,
            name = stringResource(R.string.preview_mod_name),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val file = previewFile(1, stringResource(R.string.preview_gb_file_zip), GbArchiveFormat.ZIP)
        ControlDeck(
            tab = DeckTab.Discover,
            mods = ModsUiState(loading = false),
            onSelectTab = {},
            onModsIntent = {},
            discover = { modifier ->
                DiscoverDeck(
                    browse = BrowseUiState(
                        status = BrowseStatus.Ready,
                        categories = listOf(
                            GbCategory(1, stringResource(R.string.preview_gb_category_files), 25),
                            GbCategory(2, stringResource(R.string.preview_gb_category_maps), 18),
                            GbCategory(3, stringResource(R.string.preview_gb_category_skins), 6),
                        ),
                    ),
                    details = ModDetailsUiState(focused = mod, focusedDetails = previewDetails(mod, file)),
                    onBrowseIntent = {},
                    onDetailsIntent = {},
                    onReady = {},
                    modifier = modifier,
                )
            },
        )
    }
}

/** Typing on the Thor's deck: Import and Play step aside so the field and every key fit. */
@FsDeckPreviews
@Composable
private fun DiscoverDeckTypingOnThorPreview() {
    FsTheme {
        ControlDeck(
            tab = DeckTab.Discover,
            mods = ModsUiState(loading = false),
            onSelectTab = {},
            onModsIntent = {},
            typing = true,
            discover = { modifier ->
                DiscoverDeck(
                    browse = BrowseUiState(status = BrowseStatus.Ready, query = stringResource(R.string.preview_gb_query)),
                    details = ModDetailsUiState(),
                    onBrowseIntent = {},
                    onDetailsIntent = {},
                    onReady = {},
                    typing = true,
                    modifier = modifier,
                )
            },
        )
    }
}

@Composable
private fun RailDiscoverPreview(details: ModDetailsUiState) {
    ControlDeck(
        tab = DeckTab.Discover,
        mods = ModsUiState(loading = false),
        onSelectTab = {},
        onModsIntent = {},
        form = DeckForm.Rail,
        discover = { modifier ->
            DiscoverDeck(
                browse = BrowseUiState(
                    status = BrowseStatus.Ready,
                    categories = listOf(
                        GbCategory(1, stringResource(R.string.preview_gb_category_files), 25),
                        GbCategory(2, stringResource(R.string.preview_gb_category_maps), 18),
                        GbCategory(3, stringResource(R.string.preview_gb_category_skins), 6),
                    ),
                ),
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

/** The rail: no Import and Play row; the panel scrolls to the card's full name, file and error. */
@FsRailPreviews
@Composable
private fun DiscoverDeckOnRailPreview() {
    FsTheme {
        val mod = previewMod(
            id = 1,
            name = stringResource(R.string.preview_mod_name),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val file = previewFile(1, stringResource(R.string.preview_gb_file_zip), GbArchiveFormat.ZIP)
        RailDiscoverPreview(
            details = ModDetailsUiState(
                focused = mod,
                focusedDetails = previewDetails(mod, file),
                install = InstallStatus.Failed(file.id, BrowseProblem.Error(stringResource(R.string.preview_gb_install_error))),
            ),
        )
    }
}

/** The rail with a card that has no button: the card itself takes gamepad focus. */
@FsRailPreviews
@Composable
private fun DiscoverDeckOnRailBlockedPreview() {
    FsTheme {
        val mod = previewMod(
            id = 2,
            name = stringResource(R.string.preview_mod_name_2),
            author = stringResource(R.string.preview_gb_author),
            category = stringResource(R.string.preview_gb_category),
        )
        val file = previewFile(2, stringResource(R.string.preview_gb_file_archived), GbArchiveFormat.ZIP, GbFileBlocker.ARCHIVED)
        RailDiscoverPreview(details = ModDetailsUiState(focused = mod, focusedDetails = previewDetails(mod, file)))
    }
}
