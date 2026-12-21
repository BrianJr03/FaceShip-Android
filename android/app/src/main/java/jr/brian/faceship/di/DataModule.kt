package jr.brian.faceship.di

import dagger.Binds
import dagger.Module
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import jr.brian.faceship.game.DeviceGameFiles
import jr.brian.faceship.game.GameFiles
import jr.brian.faceship.mods.FrontGameBananaBridge
import jr.brian.faceship.mods.FrontGameBananaRepository
import jr.brian.faceship.mods.FrontModRepository
import jr.brian.faceship.mods.GameBananaBridge
import jr.brian.faceship.mods.GameBananaRepository
import jr.brian.faceship.mods.ModRepository

@Module
@InstallIn(SingletonComponent::class)
abstract class DataModule {

    @Binds
    abstract fun modRepository(impl: FrontModRepository): ModRepository

    @Binds
    abstract fun gameFiles(impl: DeviceGameFiles): GameFiles

    @Binds
    abstract fun gameBananaBridge(impl: FrontGameBananaBridge): GameBananaBridge

    @Binds
    abstract fun gameBananaRepository(impl: FrontGameBananaRepository): GameBananaRepository
}
