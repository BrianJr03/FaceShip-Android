package jr.brian.faceship.appicon

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.Bitmap
import android.graphics.drawable.Icon
import androidx.core.content.ContextCompat
import androidx.core.net.toUri
import dagger.hilt.android.qualifiers.ApplicationContext
import javax.inject.Inject
import javax.inject.Singleton
import jr.brian.faceship.HomeActivity
import jr.brian.faceship.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.withContext

/**
 * The Starship home screen shortcut, drawn from the theme art's ship ([StarshipIcon]). The system
 * keeps its own copy of the icon; the app never saves one. Only the player can remove the shortcut.
 */
interface StarshipShortcut {
    /** One event each time the launcher reports the shortcut pinned. */
    val pinnedEvents: Flow<Unit>

    /** The current home screen app takes pin requests. */
    suspend fun supported(): Boolean

    suspend fun pinned(): Boolean

    /** Asks the launcher to pin it; the launcher confirms with the player. Needs the app in front. */
    suspend fun request(shipPath: String): Result<Unit>

    /** Redraws the pinned shortcut's icon, with no confirmation. */
    suspend fun update(shipPath: String): Result<Unit>

    /** Writes the icon as a PNG to [uri], a document the player picked. */
    suspend fun savePicture(shipPath: String, uri: String): Result<Unit>

    /** No launcher: for previews and tests that don't use it. */
    object None : StarshipShortcut {
        override val pinnedEvents: Flow<Unit> = emptyFlow()
        override suspend fun supported(): Boolean = false
        override suspend fun pinned(): Boolean = false
        override suspend fun request(shipPath: String): Result<Unit> = Result.failure(UnsupportedOperationException())
        override suspend fun update(shipPath: String): Result<Unit> = Result.failure(UnsupportedOperationException())
        override suspend fun savePicture(shipPath: String, uri: String): Result<Unit> =
            Result.failure(UnsupportedOperationException())
    }
}

@Singleton
class DeviceStarshipShortcut @Inject constructor(
    @ApplicationContext private val context: Context,
) : StarshipShortcut {

    private val manager: ShortcutManager? get() = context.getSystemService(ShortcutManager::class.java)

    override val pinnedEvents: Flow<Unit> = callbackFlow {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                trySend(Unit)
            }
        }
        ContextCompat.registerReceiver(context, receiver, IntentFilter(ACTION_PINNED), ContextCompat.RECEIVER_NOT_EXPORTED)
        awaitClose { context.unregisterReceiver(receiver) }
    }

    override suspend fun supported(): Boolean = withContext(Dispatchers.IO) {
        runCatching { manager?.isRequestPinShortcutSupported == true }.getOrDefault(false)
    }

    override suspend fun pinned(): Boolean = withContext(Dispatchers.IO) {
        runCatching { manager?.pinnedShortcuts.orEmpty().any { it.id == STARSHIP_ID && it.isEnabled } }.getOrDefault(false)
    }

    override suspend fun request(shipPath: String): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val manager = checkNotNull(manager)
            val callback = PendingIntent.getBroadcast(
                context,
                0,
                Intent(ACTION_PINNED).setPackage(context.packageName),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            check(manager.requestPinShortcut(shortcut(shipPath), callback.intentSender)) { "pin request refused" }
        }
    }

    override suspend fun update(shipPath: String): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching { check(checkNotNull(manager).updateShortcuts(listOf(shortcut(shipPath)))) { "update refused" } }
    }

    override suspend fun savePicture(shipPath: String, uri: String): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val picture = StarshipIcon.draw(context, StarshipIcon.ship(shipPath), StarshipIcon.SAVED_SIDE, visibleOnly = true)
            try {
                checkNotNull(context.contentResolver.openOutputStream(uri.toUri(), WRITE_TRUNCATE)).use { out ->
                    check(picture.compress(Bitmap.CompressFormat.PNG, PNG_QUALITY, out)) { "picture not written" }
                }
            } finally {
                picture.recycle()
            }
        }
    }

    private fun shortcut(shipPath: String): ShortcutInfo {
        val icon = StarshipIcon.draw(context, StarshipIcon.ship(shipPath), StarshipIcon.ADAPTIVE_SIDE, visibleOnly = false)
        // Same intent as the drawer icon, so a running FaceShip comes to the front instead of a second copy.
        val open = Intent(context, HomeActivity::class.java)
            .setAction(Intent.ACTION_MAIN)
            .addCategory(Intent.CATEGORY_LAUNCHER)
        val label = context.getString(R.string.app_name)
        return ShortcutInfo.Builder(context, STARSHIP_ID)
            .setShortLabel(label)
            .setLongLabel(label)
            .setIcon(Icon.createWithAdaptiveBitmap(icon))
            .setIntent(open)
            .build()
    }

    companion object {
        const val STARSHIP_ID = "starship"
        const val PICTURE_FILE_NAME = "faceship-starship.png"
        const val PICTURE_MIME_TYPE = "image/png"
        private const val ACTION_PINNED = "jr.brian.faceship.action.STARSHIP_PINNED"
        private const val WRITE_TRUNCATE = "wt"
        private const val PNG_QUALITY = 100
    }
}
