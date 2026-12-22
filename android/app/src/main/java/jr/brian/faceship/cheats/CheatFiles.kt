package jr.brian.faceship.cheats

import java.io.File

/**
 * Where cheats live under the game's home (the external files folder GameActivity passes as
 * `--android-home`): the installed game's ID from `extracted/sys/boot.bin`, and the file the game
 * reads through `SB4_CHEATS`, `sb4-recomp/cheats/<gameId>.ini`.
 */
object CheatFiles {
    private const val GAME_FILES = "extracted"
    private const val BOOT_BIN = "sys/boot.bin"
    private const val MAIN_DOL = "sys/main.dol"
    private const val SETTINGS_DIR = "sb4-recomp"
    private const val CHEATS_DIR = "cheats"
    private const val INI_SUFFIX = ".ini"
    private const val GAME_ID_LENGTH = 6
    private val GAME_ID = Regex("[A-Z0-9]{6}")

    /** A GCT file (Gecko's binary code file) starts with this, twice `00D0C0DE`. */
    private val GCT_HEADER = byteArrayOf(0x00, 0xD0.toByte(), 0xC0.toByte(), 0xDE.toByte(), 0x00, 0xD0.toByte(), 0xC0.toByte(), 0xDE.toByte())

    /** The game ID of the game installed under [home], or null when there is none or it isn't readable. */
    @JvmStatic
    fun installedGameId(home: File): String? {
        val boot = File(File(home, GAME_FILES), BOOT_BIN)
        if (!boot.isFile) return null
        val bytes = runCatching { boot.inputStream().use { it.readNBytes(GAME_ID_LENGTH) } }.getOrNull() ?: return null
        return gameIdOf(bytes)
    }

    /** The first six bytes as a game ID, when they are one. */
    fun gameIdOf(bytes: ByteArray): String? {
        if (bytes.size < GAME_ID_LENGTH) return null
        val id = String(bytes, 0, GAME_ID_LENGTH, Charsets.US_ASCII)
        return id.takeIf { GAME_ID.matches(it) }
    }

    /** The installed game's program, which the code parser checks codes against; may not exist. */
    fun mainDol(home: File): File = File(File(home, GAME_FILES), MAIN_DOL)

    fun iniFile(home: File, gameId: String): File = File(File(File(home, SETTINGS_DIR), CHEATS_DIR), gameId + INI_SUFFIX)

    /** The codes file for the game installed under [home], when it has codes that are on; else null. */
    @JvmStatic
    fun launchFile(home: File): File? {
        val id = installedGameId(home) ?: return null
        return iniFile(home, id).takeIf { it.isFile && it.length() > 0 }
    }

    /** Whether [bytes] are a GCT file, by its header. */
    fun isGct(bytes: ByteArray): Boolean =
        bytes.size >= GCT_HEADER.size && GCT_HEADER.indices.all { bytes[it] == GCT_HEADER[it] }

    /**
     * The name a GCT file's one code gets: the file's [displayName] without its extension, or null
     * when there is no usable name.
     */
    fun gctCodeName(displayName: String?): String? {
        val name = displayName?.replace('\n', ' ')?.replace('\r', ' ')?.trim().orEmpty()
        val dot = name.lastIndexOf('.')
        return (if (dot > 0) name.substring(0, dot) else name).trim().takeIf { it.isNotEmpty() }
    }
}
