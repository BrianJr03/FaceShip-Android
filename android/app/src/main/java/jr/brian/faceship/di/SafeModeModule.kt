package jr.brian.faceship.di

import dagger.Binds
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import jr.brian.faceship.safemode.Clock
import jr.brian.faceship.safemode.CrashSource
import jr.brian.faceship.safemode.DeviceCrashSource
import jr.brian.faceship.safemode.PrefsSafeModeStore
import jr.brian.faceship.safemode.SafeModeStore

@Module
@InstallIn(SingletonComponent::class)
abstract class SafeModeModule {

    @Binds
    abstract fun safeModeStore(impl: PrefsSafeModeStore): SafeModeStore

    @Binds
    abstract fun crashSource(impl: DeviceCrashSource): CrashSource

    companion object {
        @Provides
        fun clock(): Clock = Clock(System::currentTimeMillis)
    }
}
