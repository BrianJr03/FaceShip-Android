package jr.brian.faceship.settings

import android.content.res.AssetManager
import androidx.annotation.StringRes
import androidx.compose.runtime.Immutable
import jr.brian.faceship.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Where a component in the open source licenses comes from, in the order the list shows them. */
enum class NoticeKind(val key: String, @param:StringRes val titleRes: Int) {
    App("app", R.string.licenses_kind_app),
    Native("native", R.string.licenses_kind_native),
    Rust("rust", R.string.licenses_kind_rust),
    Android("android", R.string.licenses_kind_android),
}

/** One shipped component and the notice file (in assets/licenses) that holds its license text. */
@Immutable
data class NoticeEntry(
    val kind: NoticeKind,
    val name: String,
    val version: String,
    val license: String,
    val file: String,
)

private const val NOTICES_DIR = "licenses"
private const val NOTICES_INDEX = "$NOTICES_DIR/index.tsv"
private const val INDEX_FIELDS = 5

/**
 * Reads make-notices.sh's index.tsv: kind, name, version, license, file per line. Lines it can't
 * read (an unknown kind, a missing field, a file outside the folder) are left out.
 */
fun parseNoticeIndex(text: String): List<NoticeEntry> = text.lineSequence().mapNotNull { line ->
    val fields = line.split('\t')
    if (fields.size != INDEX_FIELDS) return@mapNotNull null
    val (key, name, version, license, file) = fields
    val kind = NoticeKind.entries.firstOrNull { it.key == key } ?: return@mapNotNull null
    if (name.isBlank() || file.isBlank() || '/' in file || file.startsWith('.')) return@mapNotNull null
    NoticeEntry(kind = kind, name = name, version = version, license = license, file = file)
}.toList()

/** The components the app ships, from its assets; failure when the index is missing. */
suspend fun loadNotices(assets: AssetManager): Result<List<NoticeEntry>> = withContext(Dispatchers.IO) {
    runCatching { assets.open(NOTICES_INDEX).bufferedReader().use { parseNoticeIndex(it.readText()) } }
}

/** The license text of [entry]. */
suspend fun loadNoticeText(assets: AssetManager, entry: NoticeEntry): Result<String> = withContext(Dispatchers.IO) {
    runCatching { assets.open("$NOTICES_DIR/${entry.file}").bufferedReader().use { it.readText() } }
}
