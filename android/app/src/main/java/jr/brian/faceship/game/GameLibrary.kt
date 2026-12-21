package jr.brian.faceship.game

import android.content.Context
import java.io.File
import java.io.FileInputStream
import java.io.IOException

/** Why a game library file is there but can't be loaded. */
enum class UnusableReason {
    /** It can't be opened or read. */
    NotReadable,

    /** It isn't an ELF file (or is too short to be one). */
    NotElf,

    /** A 32-bit library; the game is 64-bit only. */
    Not64Bit,

    /** Built for another processor than arm64. */
    WrongArchitecture,
}

/** Whether the game's library (`libmain.so`, built from the player's own disc) can be loaded. */
sealed interface GameLibraryStatus {
    /** [file] looks loadable; [bundled] when it came with the APK (a local build) rather than the player. */
    data class Ready(val file: File, val bundled: Boolean) : GameLibraryStatus

    data object Missing : GameLibraryStatus

    data class Unusable(val reason: UnusableReason) : GameLibraryStatus
}

/**
 * The game's library. Shared APKs never carry it (it is made from the player's disc), so the
 * player supplies it and it lives at [file]; a local build may bundle it in the APK instead. The
 * player's copy wins. The check is cheap: the file is there and readable and its ELF header says
 * 64-bit arm64. It is not parsed further, so a damaged library can still fail to load.
 *
 * Importing the library (T67) writes [file] and then asks the home screen to refresh.
 */
object GameLibrary {
    private const val DIR = "game"
    const val FILE_NAME = "libmain.so"

    // ELF identification and header offsets (System V gABI).
    private const val HEADER_BYTES = 20
    private const val EI_CLASS = 4
    private const val EI_DATA = 5
    private const val ELFCLASS64: Byte = 2
    private const val ELFDATA2LSB: Byte = 1
    private const val E_MACHINE = 18
    private const val EM_AARCH64 = 183
    private const val BYTE_MASK = 0xFF
    private const val BITS_PER_BYTE = 8
    private val ELF_MAGIC = byteArrayOf(0x7F, 'E'.code.toByte(), 'L'.code.toByte(), 'F'.code.toByte())

    /** Where the player's copy goes: app-private, never backed up, and loadable (unlike shared storage). */
    @JvmStatic
    fun file(context: Context): File = File(File(context.noBackupFilesDir, DIR), FILE_NAME)

    /** The copy a local build carries, unpacked by the installer (useLegacyPackaging). */
    @JvmStatic
    fun bundledFile(context: Context): File = File(context.applicationInfo.nativeLibraryDir, FILE_NAME)

    /** Reads a few bytes from disk: call it off the main thread where it matters. */
    @JvmStatic
    fun status(context: Context): GameLibraryStatus = status(file(context), bundledFile(context))

    /** The [player]'s copy if there is one, else the [bundled] one, else [GameLibraryStatus.Missing]. */
    fun status(player: File, bundled: File): GameLibraryStatus = when {
        player.exists() -> check(player, bundled = false)
        bundled.exists() -> check(bundled, bundled = true)
        else -> GameLibraryStatus.Missing
    }

    private fun check(file: File, bundled: Boolean): GameLibraryStatus {
        val header = readHeader(file) ?: return GameLibraryStatus.Unusable(UnusableReason.NotReadable)
        val problem = headerProblem(header)
        return if (problem == null) GameLibraryStatus.Ready(file, bundled) else GameLibraryStatus.Unusable(problem)
    }

    /** Up to the first [HEADER_BYTES] bytes; null if [file] isn't a readable file. */
    private fun readHeader(file: File): ByteArray? {
        if (!file.isFile || !file.canRead()) return null
        return try {
            FileInputStream(file).use { it.readNBytes(HEADER_BYTES) }
        } catch (e: IOException) {
            null
        }
    }

    /** What rules out a library starting with [header]; null if it is a 64-bit little-endian arm64 ELF. */
    fun headerProblem(header: ByteArray): UnusableReason? {
        if (header.size < HEADER_BYTES) return UnusableReason.NotElf
        if (!ELF_MAGIC.indices.all { header[it] == ELF_MAGIC[it] }) return UnusableReason.NotElf
        if (header[EI_CLASS] != ELFCLASS64) return UnusableReason.Not64Bit
        if (header[EI_DATA] != ELFDATA2LSB) return UnusableReason.WrongArchitecture
        val machine = (header[E_MACHINE].toInt() and BYTE_MASK) or
            ((header[E_MACHINE + 1].toInt() and BYTE_MASK) shl BITS_PER_BYTE)
        return if (machine == EM_AARCH64) null else UnusableReason.WrongArchitecture
    }
}
