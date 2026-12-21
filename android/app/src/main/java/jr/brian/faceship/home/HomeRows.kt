package jr.brian.faceship.home

/** The mod section of the home list, flattened so a single lazy `items` call renders it. */
sealed interface HomeRow {
    /** Stable per mod name whichever section it is in, so focus follows a toggled mod. */
    val key: String
    val contentType: String

    data class Header(val on: Boolean) : HomeRow {
        override val key: String get() = if (on) KEY_HEADER_ON else KEY_HEADER_OFF
        override val contentType: String get() = TYPE_HEADER
    }

    data class Mod(val mod: ModItem) : HomeRow {
        override val key: String get() = KEY_MOD_PREFIX + mod.name
        override val contentType: String get() = TYPE_MOD
    }

    private companion object {
        const val KEY_HEADER_ON = "header-on"
        const val KEY_HEADER_OFF = "header-off"
        const val KEY_MOD_PREFIX = "mod:"
        const val TYPE_HEADER = "header"
        const val TYPE_MOD = "mod"
    }
}

/** The On header and mods in load order, then the Off header and the rest; empty sections drop. */
fun homeRows(mods: List<ModItem>): List<HomeRow> {
    val (on, off) = mods.partition { it.enabled }
    return buildList {
        if (on.isNotEmpty()) {
            add(HomeRow.Header(on = true))
            on.mapTo(this) { HomeRow.Mod(it) }
        }
        if (off.isNotEmpty()) {
            add(HomeRow.Header(on = false))
            off.mapTo(this) { HomeRow.Mod(it) }
        }
    }
}
