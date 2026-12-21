package jr.brian.faceship.themeart

import android.content.Context
import java.io.File
import jr.brian.faceship.settings.AppSettings
import jr.brian.faceship.settings.ThemeChoice

/**
 * The player's "Use game art" switch. The one place the screens read it: on until the setting
 * exists, then [settings]'s value.
 */
fun useGameArt(@Suppress("UNUSED_PARAMETER") settings: AppSettings): Boolean = true

/** The art the screens draw: built art, in Galaxy, with the switch on; null shows the fallbacks. */
fun themeArtFor(theme: ThemeChoice, useGameArt: Boolean, state: ThemeArtState): ThemeArt? =
    if (theme == ThemeChoice.Galaxy && useGameArt) (state as? ThemeArtState.Ready)?.art else null

/**
 * The saved art as the game's process sees it: read once, no rebuilds. Blocking; null when there
 * is none or it can't be read.
 */
fun readSavedThemeArt(context: Context): ThemeArt? = runCatching {
    ThemeArtStore(File(context.noBackupFilesDir, DeviceThemeArtRepository.THEME_ART_DIR)).load()?.art
}.getOrNull()

/** What the top of the Loadout showcase shows. */
sealed interface ShowcaseHeader {
    data object None : ShowcaseHeader
    data class Logo(val path: String) : ShowcaseHeader
    data object AppName : ShowcaseHeader
}

/** The header for a theme that has one ([themeHasHeader]): the game's logo, else the app name. */
fun showcaseHeader(themeHasHeader: Boolean, art: ThemeArt?): ShowcaseHeader = when {
    !themeHasHeader -> ShowcaseHeader.None
    art?.logo != null -> ShowcaseHeader.Logo(art.logo)
    else -> ShowcaseHeader.AppName
}

/** Where a screen's ground is drawn: only the top screen's showcase gets the skybox. */
enum class ArtGround { Showcase, Deck }

/** The skybox behind [ground], or null for the plain void. */
fun backdropFor(ground: ArtGround, art: ThemeArt?): String? =
    if (ground == ArtGround.Showcase) art?.backdrop else null

/** Home's corner mark: the game's Starship, else the drawn planet. */
sealed interface HeroMarkArt {
    data class Ship(val path: String) : HeroMarkArt
    data object Planet : HeroMarkArt
}

fun heroMarkArt(art: ThemeArt?): HeroMarkArt = art?.ship?.let(HeroMarkArt::Ship) ?: HeroMarkArt.Planet

/** How far a picture from the game files got; anything but [Shown] draws the fallback or nothing. */
enum class ArtLoad {
    /** Still decoding: nothing yet, so the fallback doesn't flash in and out. */
    Waiting,
    Shown,

    /** Missing or unreadable file. */
    Fallback,
    ;

    companion object {
        fun of(path: String?, loaded: Boolean, failed: Boolean): ArtLoad = when {
            path == null || failed -> Fallback
            loaded -> Shown
            else -> Waiting
        }
    }
}

/** A success moment: Star Bits fly out, or under reduced motion they only fade in place. */
enum class SuccessFlourish { Burst, Fade, None }

fun successFlourish(themeHasBurst: Boolean, reducedMotion: Boolean): SuccessFlourish = when {
    !themeHasBurst -> SuccessFlourish.None
    reducedMotion -> SuccessFlourish.Fade
    else -> SuccessFlourish.Burst
}
