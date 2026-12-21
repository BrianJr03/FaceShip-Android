package jr.brian.faceship.themeart

import kotlinx.coroutines.flow.MutableStateFlow

/** Records what was asked; tests move [state] themselves. */
class FakeThemeArtRepository(initial: ThemeArtState = ThemeArtState.None) : ThemeArtRepository {
    override val state = MutableStateFlow(initial)
    var builds = 0
    var refreshes = 0
    var cancels = 0
    var clears = 0
    var bytes = 0L

    override fun refresh() {
        refreshes++
    }

    override fun build() {
        builds++
        state.value = ThemeArtState.Building(0f)
    }

    override fun cancel() {
        cancels++
    }

    override fun clear() {
        clears++
        state.value = ThemeArtState.None
    }

    override suspend fun savedBytes(): Long = bytes
}
