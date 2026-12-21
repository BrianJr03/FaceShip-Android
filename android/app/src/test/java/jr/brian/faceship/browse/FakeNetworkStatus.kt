package jr.brian.faceship.browse

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow

/** [online] answers [isOnline]; [change] sends to whoever listens to [onlineChanges]. */
class FakeNetworkStatus(var online: Boolean = true) : NetworkStatus {

    val changes = MutableSharedFlow<Boolean>(extraBufferCapacity = 8)

    override fun isOnline(): Boolean = online

    override fun onlineChanges(): Flow<Boolean> = changes

    fun change(isOnline: Boolean) {
        online = isOnline
        changes.tryEmit(isOnline)
    }
}
