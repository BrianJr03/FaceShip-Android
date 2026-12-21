package jr.brian.faceship.appicon

import jr.brian.faceship.settings.GameDataStatus
import jr.brian.faceship.themeart.ThemeArtRepository
import jr.brian.faceship.themeart.ThemeArtState
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * The app icon choices for the Settings view model: asks the system whether the Starship is
 * pinned, pins or redraws it, and saves its picture. [files] is the game files as last looked at;
 * [pickPictureTarget] opens the system Save dialog.
 */
class AppIconController(
    private val scope: CoroutineScope,
    private val shortcut: StarshipShortcut,
    private val themeArt: ThemeArtRepository,
    private val files: () -> GameDataStatus?,
    private val pickPictureTarget: suspend () -> Unit,
) {
    private val _status = MutableStateFlow(AppIconStatus())
    val status: StateFlow<AppIconStatus> = _status.asStateFlow()

    /** Settings is on screen with the app in front, so a pin request may open the launcher's confirmation. */
    private var visible = false
    private var pressedOnBottom = false

    /** A pin request went out; the app coming back means the launcher's confirmation closed. */
    private var awaitingResume = false
    private var lastShip: String? = null

    init {
        scope.launch { followArt() }
        scope.launch { shortcut.pinnedEvents.collect { check(resumed = false) } }
    }

    private fun art(): StarshipArt = starshipArt(files(), themeArt.state.value)

    /** Asks the system again; [resumed] when the app came back, which closes a pending confirmation. */
    fun check(resumed: Boolean) {
        val refocus = resumed && awaitingResume
        if (resumed) awaitingResume = false
        scope.launch {
            val supported = shortcut.supported()
            val pinned = shortcut.pinned()
            _status.update { now ->
                val added = pinned && !now.pinned && now.confirming != null
                val closed = now.confirming != null && (pinned || resumed)
                now.copy(
                    supported = supported,
                    pinned = pinned,
                    confirming = if (closed) null else now.confirming,
                    notice = when {
                        added -> AppIconNotice.Added
                        !pinned && now.notice == AppIconNotice.PlanetHelp -> null
                        else -> now.notice
                    },
                    refocus = if (refocus) now.refocus + 1 else now.refocus,
                )
            }
        }
    }

    fun setVisible(on: Boolean) {
        visible = on
        if (on) check(resumed = true)
    }

    fun pressPlanet() {
        _status.update { it.copy(notice = planetNotice(it)) }
    }

    fun pressStarship(onBottomScreen: Boolean) {
        pressedOnBottom = onBottomScreen
        val art = art()
        _status.update { it.copy(notice = null) }
        when (starshipPress(art, _status.value)) {
            StarshipPress.Nothing, StarshipPress.GoToGameFiles -> Unit
            StarshipPress.GetArt -> {
                _status.update { it.copy(pinAfterArt = true) }
                themeArt.build()
            }
            StarshipPress.Pin -> pin((art as StarshipArt.Ready).path)
            StarshipPress.Update -> update((art as StarshipArt.Ready).path, announce = true)
            StarshipPress.SavePicture -> savePicture()
        }
    }

    fun cancelArt() {
        _status.update { it.copy(pinAfterArt = false) }
    }

    fun savePicture() {
        if (art() !is StarshipArt.Ready) return
        scope.launch { pickPictureTarget() }
    }

    /** The document the player picked in the Save dialog, or null when it was canceled. */
    fun writePicture(uri: String?) {
        val art = art() as? StarshipArt.Ready ?: return
        if (uri == null) return
        scope.launch {
            val notice = shortcut.savePicture(art.path, uri).fold(onSuccess = { AppIconNotice.Saved }, onFailure = { AppIconNotice.SaveFailed })
            _status.update { it.copy(notice = notice) }
        }
    }

    private fun pin(ship: String) {
        val confirm = if (pressedOnBottom) PinConfirm.TopScreen else PinConfirm.Here
        _status.update { it.copy(confirming = confirm) }
        awaitingResume = true
        scope.launch {
            shortcut.request(ship).onFailure {
                awaitingResume = false
                _status.update { it.copy(confirming = null, notice = AppIconNotice.PinFailed) }
            }
        }
    }

    private fun update(ship: String, announce: Boolean) {
        scope.launch {
            val result = shortcut.update(ship)
            if (announce) {
                _status.update { it.copy(notice = if (result.isSuccess) AppIconNotice.Updated else AppIconNotice.PinFailed) }
            }
        }
    }

    /**
     * Art a press asked for goes on to pin (or redraw) only while Settings is still showing; new
     * art while the Starship is pinned (a rebuild, other game files) redraws it quietly.
     */
    private suspend fun followArt() {
        themeArt.state.collect { now ->
            val ship = (now as? ThemeArtState.Ready)?.art?.ship
            val status = _status.value
            if (status.pinAfterArt) {
                if (now !is ThemeArtState.Building) _status.update { it.copy(pinAfterArt = false) }
                if (ship != null && visible) {
                    when {
                        status.pinned -> update(ship, announce = true)
                        status.supported -> pin(ship)
                    }
                }
            } else if (status.pinned && ship != null && lastShip != null && ship != lastShip) {
                update(ship, announce = false)
            }
            if (ship != null) lastShip = ship
        }
    }
}
