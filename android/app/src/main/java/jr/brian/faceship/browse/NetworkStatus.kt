package jr.brian.faceship.browse

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import dagger.hilt.android.qualifiers.ApplicationContext
import javax.inject.Inject
import javax.inject.Singleton
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.emptyFlow

/** Whether the device has a network with internet, to tell "offline" from GameBanana failing. */
fun interface NetworkStatus {
    fun isOnline(): Boolean

    /** Whether the default network has internet, while collected. Never emits by default. */
    fun onlineChanges(): Flow<Boolean> = emptyFlow()
}

@Singleton
class SystemNetworkStatus @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : NetworkStatus {

    override fun isOnline(): Boolean {
        val connectivity = context.getSystemService(ConnectivityManager::class.java) ?: return true
        val capabilities = connectivity.getNetworkCapabilities(connectivity.activeNetwork) ?: return false
        return capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    }

    override fun onlineChanges(): Flow<Boolean> = callbackFlow {
        val connectivity = context.getSystemService(ConnectivityManager::class.java)
        if (connectivity == null) {
            close()
            return@callbackFlow
        }
        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
                trySend(capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET))
            }

            override fun onLost(network: Network) {
                trySend(false)
            }
        }
        connectivity.registerDefaultNetworkCallback(callback)
        awaitClose { connectivity.unregisterNetworkCallback(callback) }
    }.distinctUntilChanged()
}

/** Offline when there is no network, else the failure's own reason. */
internal fun NetworkStatus.problemOf(error: Throwable): BrowseProblem =
    if (!isOnline()) {
        BrowseProblem.Offline
    } else {
        BrowseProblem.Error(error.message?.takeIf { it.isNotBlank() } ?: error.javaClass.simpleName)
    }
