package jr.brian.faceship.cheats

import androidx.compose.runtime.Immutable

/**
 * One Gecko code the player imported. [lines] are `XXXXXXXX YYYYYYYY` pairs as the file had them;
 * [unsupported] says why the game can't run it, and such a code is never on. [gct] marks a code
 * imported from a GCT file, which holds all of that file's codes as one.
 */
@Immutable
data class CheatCode(
    val name: String,
    val lines: List<String>,
    val notes: List<String> = emptyList(),
    val enabled: Boolean = false,
    val unsupported: CheatUnsupported? = null,
    val gct: Boolean = false,
) {
    val supported: Boolean get() = unsupported == null
}

/** Why a code can't run yet, from the Rust side's `unsupported`. */
@Immutable
sealed interface CheatUnsupported {
    /** A Gecko code type the game doesn't run yet, two hex digits such as `C2`. */
    data class CodeType(val type: String) : CheatUnsupported

    /** Has placeholders (`XXXX`) the player has to fill in first. */
    data object Fill : CheatUnsupported

    /** Ends partway through a code. */
    data object Truncated : CheatUnsupported

    /** Writes into the game's program, which the recompiled game doesn't run from memory. */
    data object Program : CheatUnsupported

    /** Anything else the Rust side names. */
    data class Other(val key: String) : CheatUnsupported

    companion object {
        private val CODE_TYPE = Regex("[0-9A-Fa-f]{2}")

        fun fromKey(key: String?): CheatUnsupported? = when {
            key.isNullOrEmpty() -> null
            key == CheatCodec.UNSUPPORTED_FILL -> Fill
            key == CheatCodec.UNSUPPORTED_TRUNCATED -> Truncated
            key == CheatCodec.UNSUPPORTED_PROGRAM -> Program
            CODE_TYPE.matches(key) -> CodeType(key.uppercase())
            else -> Other(key)
        }

        fun keyOf(unsupported: CheatUnsupported?): String? = when (unsupported) {
            null -> null
            Fill -> CheatCodec.UNSUPPORTED_FILL
            Truncated -> CheatCodec.UNSUPPORTED_TRUNCATED
            Program -> CheatCodec.UNSUPPORTED_PROGRAM
            is CodeType -> unsupported.type
            is Other -> unsupported.key
        }
    }
}

/** A parsed code file: the game ID on its first line (code lists only), and its codes. */
data class ParsedCheats(val gameId: String?, val codes: List<CheatCode>)

/** What an import did: [added] codes read from the file, and the file's [fileGameId] when it named one. */
data class CheatImport(val codes: List<CheatCode>, val added: Int, val fileGameId: String?)
