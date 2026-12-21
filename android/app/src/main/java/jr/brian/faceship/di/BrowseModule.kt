package jr.brian.faceship.di

import dagger.Binds
import dagger.Module
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import jr.brian.faceship.browse.NetworkStatus
import jr.brian.faceship.browse.SystemNetworkStatus

@Module
@InstallIn(SingletonComponent::class)
abstract class BrowseModule {

    @Binds
    abstract fun networkStatus(impl: SystemNetworkStatus): NetworkStatus
}
