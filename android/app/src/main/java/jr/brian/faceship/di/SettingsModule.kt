package jr.brian.faceship.di

import dagger.Binds
import dagger.Module
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import jr.brian.faceship.appicon.DeviceStarshipShortcut
import jr.brian.faceship.appicon.StarshipShortcut
import jr.brian.faceship.settings.DeviceGameDataRepository
import jr.brian.faceship.settings.GameDataRepository
import jr.brian.faceship.settings.PrefsSettingsRepository
import jr.brian.faceship.settings.SettingsRepository

@Module
@InstallIn(SingletonComponent::class)
abstract class SettingsModule {

    @Binds
    abstract fun settingsRepository(impl: PrefsSettingsRepository): SettingsRepository

    @Binds
    abstract fun gameDataRepository(impl: DeviceGameDataRepository): GameDataRepository

    @Binds
    abstract fun starshipShortcut(impl: DeviceStarshipShortcut): StarshipShortcut
}
