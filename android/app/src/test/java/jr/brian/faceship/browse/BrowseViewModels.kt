package jr.brian.faceship.browse

import jr.brian.faceship.mods.GameBananaRepository
import jr.brian.faceship.mods.RiivolutionCheck
import jr.brian.faceship.settings.FakeSharedPreferences
import jr.brian.faceship.settings.PrefsSettingsRepository
import kotlinx.coroutines.Dispatchers

/** A [BrowseViewModel] over in-memory settings ([prefs]) and its own [RiivolutionCheck]. */
fun browseViewModel(
    repository: GameBananaRepository,
    network: NetworkStatus,
    prefs: FakeSharedPreferences = FakeSharedPreferences(),
    checker: RiivolutionCheck = RiivolutionCheck(repository),
): BrowseViewModel =
    BrowseViewModel(repository, network, PrefsSettingsRepository(lazyOf(prefs), Dispatchers.Unconfined), checker)
