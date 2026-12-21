package jr.brian.faceship.browse

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import dagger.hilt.android.qualifiers.ApplicationContext
import javax.inject.Inject
import javax.inject.Singleton

/** Whether the device has a network with internet, to tell "offline" from GameBanana failing. */
fun interface NetworkStatus {
    fun isOnline(): Boolean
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
}

/** Offline when there is no network, else the failure's own reason. */
internal fun NetworkStatus.problemOf(error: Throwable): BrowseProblem =
    if (!isOnline()) {
        BrowseProblem.Offline
    } else {
        BrowseProblem.Error(error.message?.takeIf { it.isNotBlank() } ?: error.javaClass.simpleName)
    }
