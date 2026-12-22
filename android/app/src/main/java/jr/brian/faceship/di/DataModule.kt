package jr.brian.faceship.di

import dagger.Binds
import dagger.Module
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import jr.brian.faceship.cheats.CheatRepository
import jr.brian.faceship.cheats.DeviceCheatRepository
import jr.brian.faceship.disc.DeviceDiscRepository
import jr.brian.faceship.drivers.DeviceDriverStoreRepository
import jr.brian.faceship.drivers.DeviceGameExitSource
import jr.brian.faceship.drivers.DriverStoreRepository
import jr.brian.faceship.drivers.EglGpuProbe
import jr.brian.faceship.drivers.GameExitSource
import jr.brian.faceship.drivers.GpuProbe
import jr.brian.faceship.disc.DiscRepository
import jr.brian.faceship.game.DeviceGameBundleInstaller
import jr.brian.faceship.game.DeviceGameLibraryInstaller
import jr.brian.faceship.game.DeviceGameLibraryRepository
import jr.brian.faceship.game.GameBundleInstaller
import jr.brian.faceship.game.GameLibraryInstaller
import jr.brian.faceship.game.GameLibraryRepository
import jr.brian.faceship.mods.CoverRepository
import jr.brian.faceship.mods.FrontGameBananaBridge
import jr.brian.faceship.mods.FrontGameBananaRepository
import jr.brian.faceship.mods.FrontModRepository
import jr.brian.faceship.mods.GameBananaBridge
import jr.brian.faceship.mods.GameBananaRepository
import jr.brian.faceship.mods.GbCoverRepository
import jr.brian.faceship.mods.ModRepository
import jr.brian.faceship.themeart.DeviceThemeArtRepository
import jr.brian.faceship.themeart.ThemeArtRepository

@Module
@InstallIn(SingletonComponent::class)
abstract class DataModule {

    @Binds
    abstract fun modRepository(impl: FrontModRepository): ModRepository

    @Binds
    abstract fun gameBananaBridge(impl: FrontGameBananaBridge): GameBananaBridge

    @Binds
    abstract fun gameBananaRepository(impl: FrontGameBananaRepository): GameBananaRepository

    @Binds
    abstract fun coverRepository(impl: GbCoverRepository): CoverRepository

    @Binds
    abstract fun themeArtRepository(impl: DeviceThemeArtRepository): ThemeArtRepository

    @Binds
    abstract fun gameLibraryRepository(impl: DeviceGameLibraryRepository): GameLibraryRepository

    @Binds
    abstract fun gameLibraryInstaller(impl: DeviceGameLibraryInstaller): GameLibraryInstaller

    @Binds
    abstract fun discRepository(impl: DeviceDiscRepository): DiscRepository

    @Binds
    abstract fun gameBundleInstaller(impl: DeviceGameBundleInstaller): GameBundleInstaller

    @Binds
    abstract fun driverStoreRepository(impl: DeviceDriverStoreRepository): DriverStoreRepository

    @Binds
    abstract fun gameExitSource(impl: DeviceGameExitSource): GameExitSource

    @Binds
    abstract fun gpuProbe(impl: EglGpuProbe): GpuProbe

    @Binds
    abstract fun cheatRepository(impl: DeviceCheatRepository): CheatRepository
}
