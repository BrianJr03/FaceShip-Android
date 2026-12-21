package jr.brian.faceship.mods

/** One mod in a GameBanana list or search. */
data class GbMod(
    val id: Long,
    val name: String,
    val author: String,
    val category: String,
    val version: String,
    /** A picture sized for a card, on GameBanana's image host. */
    val thumbnailUrl: String?,
    val likes: Long,
    val views: Long,
    /** Last updated, else added (seconds since 1970). */
    val updatedEpochSeconds: Long,
)

/** One of the game's mod categories on GameBanana (Maps, Skins, ...), named as GameBanana does. */
data class GbCategory(
    val id: Long,
    val name: String,
    val modCount: Long,
)

data class GbPage(
    val mods: List<GbMod>,
    /** How many mods the whole list has. */
    val total: Long,
    /** Whether this was the last page. */
    val complete: Boolean,
)

data class GbScreenshot(
    val smallUrl: String,
    val largeUrl: String,
    val caption: String,
)

enum class GbArchiveFormat(val key: String) {
    ZIP("zip"),
    SEVEN_ZIP("7z"),
    RAR("rar"),
    ;

    companion object {
        fun fromKey(key: String?): GbArchiveFormat? = entries.firstOrNull { it.key == key }
    }
}

/** Why a file cannot be installed on Android. */
enum class GbFileBlocker(val key: String) {
    /** A placeholder: the real download is elsewhere. */
    EMPTY("empty"),
    ARCHIVED("archived"),
    /** GameBanana's virus scan did not call it clean. */
    NOT_CLEAN("not_clean"),
    NO_MD5("no_md5"),
    /** A rar archive: no unpacker for it on Android under a GPL-compatible license. */
    RAR("rar"),
    NOT_ARCHIVE("not_archive"),
    ;

    companion object {
        fun fromKey(key: String?): GbFileBlocker? = entries.firstOrNull { it.key == key }
    }
}

data class GbFile(
    val id: Long,
    val name: String,
    val sizeBytes: Long,
    val md5: String,
    val format: GbArchiveFormat?,
    val description: String,
    val downloads: Long,
    val installable: Boolean,
    val blocker: GbFileBlocker?,
)

/**
 * [files] main file first: most downloaded, then largest, then GameBanana's order. GameBanana's
 * first file is often an old or cancelled build.
 */
fun mainFirst(files: List<GbFile>): List<GbFile> =
    files.sortedWith(compareByDescending<GbFile> { it.downloads }.thenByDescending { it.sizeBytes })

/** The files that install here (all of them when none does), main file first: see [mainFirst]. */
fun GbModDetails.mainFiles(): List<GbFile> = mainFirst(files.filter { it.installable }.ifEmpty { files })

data class GbModDetails(
    val id: Long,
    val name: String,
    val author: String,
    val category: String,
    val version: String,
    /** A one-line summary, empty when the author left GameBanana's default. */
    val summary: String,
    /** The mod page's text as plain text. */
    val description: String,
    val downloads: Long,
    val likes: Long,
    val views: Long,
    val updatedEpochSeconds: Long,
    val screenshots: List<GbScreenshot>,
    val files: List<GbFile>,
    /** Other sites the mod is shared on (not downloaded from here). */
    val elsewhere: List<String>,
    val pageUrl: String,
)

/** The order of the whole list (no search): the most downloaded or the newest first. */
enum class GbSort { MostDownloaded, Newest }

/** Where a GameBanana install is. Ends with [Installed] or [Failed]. */
sealed interface GbInstallState {
    data class Downloading(val doneBytes: Long, val totalBytes: Long) : GbInstallState
    data object Installing : GbInstallState
    data class Installed(val folders: List<String>) : GbInstallState
    data class Failed(val error: Throwable) : GbInstallState
}

/**
 * What GameBanana's list of a file's archive says, read by the installer's rule (a folder named
 * `riivolution` with an XML file directly in it). [Unknown] when the list is empty or not scanned.
 */
enum class GbFileContents { Riivolution, NotRiivolution, Unknown }
