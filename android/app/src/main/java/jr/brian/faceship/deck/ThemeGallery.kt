package jr.brian.faceship.deck

import android.content.res.Configuration
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import jr.brian.faceship.R
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.loadouts.LoadoutsUiState
import jr.brian.faceship.settings.SettingsUiState
import jr.brian.faceship.settings.ThemeChoice
import jr.brian.faceship.ui.theme.FsTheme

// The Thor's screens in dp, stacked as they sit on the device.
private const val TOP_WIDTH = 832
private const val SCREEN_HEIGHT = 468
private const val DECK_WIDTH = 538
private const val GALLERY_HEIGHT = 952

@Preview(name = "Light", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = TOP_WIDTH, heightDp = GALLERY_HEIGHT, showBackground = true)
@Preview(name = "Dark", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = TOP_WIDTH, heightDp = GALLERY_HEIGHT, showBackground = true)
private annotation class GalleryPreviews

@Preview(name = "Always dark", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = TOP_WIDTH, heightDp = GALLERY_HEIGHT, showBackground = true)
private annotation class GalleryDarkOnlyPreview

/** One theme on both screens: the Loadout showcase on top, the deck's Settings (with the picker) below. */
@Composable
private fun ThemeGallery(theme: ThemeChoice) {
    FsTheme(theme = theme, reducedMotion = true) {
        val mods = galleryMods()
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
        ) {
            LoadoutShowcase(
                state = mods,
                onIntent = {},
                deckShowing = true,
                onMods = {},
                modifier = Modifier.size(TOP_WIDTH.dp, SCREEN_HEIGHT.dp),
            )
            ControlDeck(
                tab = DeckTab.Settings,
                mods = mods,
                onSelectTab = {},
                onModsIntent = {},
                discover = {},
                settings = SettingsUiState(theme = theme),
                loadouts = LoadoutsUiState(loading = false),
                modifier = Modifier.size(DECK_WIDTH.dp, SCREEN_HEIGHT.dp),
            )
        }
    }
}

@Composable
private fun galleryMods(): ModsUiState {
    val name = stringResource(R.string.preview_mod_name)
    return ModsUiState(
        loading = false,
        mods = listOf(
            ModItem(name, enabled = true, position = 1, xmls = listOf(stringResource(R.string.preview_mod_xml))),
            ModItem(stringResource(R.string.preview_mod_name_2), enabled = true, position = 2),
            ModItem(stringResource(R.string.preview_mod_name_3), enabled = false),
        ),
        selectedMod = name,
    )
}

@GalleryPreviews
@Composable
private fun ObservatoryGalleryPreview() = ThemeGallery(ThemeChoice.Observatory)

@GalleryPreviews
@Composable
private fun DawnGalleryPreview() = ThemeGallery(ThemeChoice.Dawn)

@GalleryPreviews
@Composable
private fun DeepSpaceGalleryPreview() = ThemeGallery(ThemeChoice.DeepSpace)

@GalleryDarkOnlyPreview
@Composable
private fun OledGalleryPreview() = ThemeGallery(ThemeChoice.Oled)

@GalleryDarkOnlyPreview
@Composable
private fun GalaxyGalleryPreview() = ThemeGallery(ThemeChoice.Galaxy)
