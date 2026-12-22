package jr.brian.faceship.cheats

import org.json.JSONArray
import org.json.JSONObject

/** The code file parse failed; [message] is the Rust side's English text. */
class CheatParseException(message: String) : Exception(message)

/**
 * Pure conversions for the cheat list: the Rust side's parse answer, the app's own saved list,
 * merging an import into it, and the Dolphin ini the game reads.
 */
object CheatCodec {
    const val UNSUPPORTED_FILL = "fill"
    const val UNSUPPORTED_TRUNCATED = "truncated"
    const val UNSUPPORTED_PROGRAM = "program"

    private const val KEY_ERROR = "error"
    private const val KEY_GAME_ID = "gameId"
    private const val KEY_CODES = "codes"
    private const val KEY_NAME = "name"
    private const val KEY_NOTES = "notes"
    private const val KEY_LINES = "lines"
    private const val KEY_ENABLED = "enabled"
    private const val KEY_UNSUPPORTED = "unsupported"
    private const val KEY_GCT = "gct"
    private const val INI_SECTION = "[Gecko]"
    private const val INI_NAME_PREFIX = "$"

    /**
     * The answer of `FrontBridge.parseCheats`. A code's `enabled` is kept only when the file said
     * true; unsupported codes are always off.
     */
    fun parseAnswer(raw: String?): ParsedCheats {
        val json = runCatching { JSONObject(raw ?: throw CheatParseException("no answer")) }
            .getOrElse { throw (it as? CheatParseException) ?: CheatParseException("unreadable answer") }
        if (json.has(KEY_ERROR)) throw CheatParseException(json.getString(KEY_ERROR))
        val gameId = json.optStringOrNull(KEY_GAME_ID)
        val codes = json.optJSONArray(KEY_CODES) ?: JSONArray()
        return ParsedCheats(gameId = gameId, codes = List(codes.length()) { codeOf(codes.getJSONObject(it)) })
    }

    /** The app's saved list, the same shape as the parse answer's codes. */
    fun encodeStore(codes: List<CheatCode>): String {
        val array = JSONArray()
        codes.forEach { code ->
            array.put(
                JSONObject()
                    .put(KEY_NAME, code.name)
                    .put(KEY_NOTES, JSONArray(code.notes))
                    .put(KEY_LINES, JSONArray(code.lines))
                    .put(KEY_ENABLED, code.enabled)
                    .put(KEY_UNSUPPORTED, CheatUnsupported.keyOf(code.unsupported) ?: JSONObject.NULL)
                    .apply { if (code.gct) put(KEY_GCT, true) },
            )
        }
        return JSONObject().put(KEY_CODES, array).toString()
    }

    fun decodeStore(text: String): List<CheatCode> {
        val codes = JSONObject(text).optJSONArray(KEY_CODES) ?: return emptyList()
        return List(codes.length()) { codeOf(codes.getJSONObject(it)) }
    }

    /**
     * [current] with [imported] merged in by name: a code of the same name is replaced where it
     * stood, keeping its on/off unless the file says it is on; new codes go to the end in the
     * file's order. A name the file has twice keeps its last.
     */
    fun merge(current: List<CheatCode>, imported: List<CheatCode>): List<CheatCode> {
        val merged = current.toMutableList()
        imported.forEach { code ->
            val at = merged.indexOfFirst { it.name == code.name }
            val wasOn = at >= 0 && merged[at].enabled
            val next = code.copy(enabled = code.supported && (code.enabled || wasOn))
            if (at >= 0) merged[at] = next else merged += next
        }
        return merged
    }

    /** Dolphin's `[Gecko]` section with only the codes that are on and can run; null when none. */
    fun iniText(codes: List<CheatCode>): String? =
        geckoText(codes.filter { it.enabled && it.supported && it.lines.isNotEmpty() })

    /**
     * [stored] with each supported code's support checked again by [parse] (the Rust side, for
     * codes kept from before it knew a reason), all in one parse. A code that can no longer run is
     * turned off; one the answer doesn't name keeps what it had. Null when nothing changed.
     */
    fun recheck(stored: List<CheatCode>, parse: (String) -> String?): List<CheatCode>? {
        val text = geckoText(stored.filter { it.supported && it.lines.isNotEmpty() }) ?: return null
        val answer = parseAnswer(parse(text)).codes.associateBy { it.name }
        var changed = false
        val next = stored.map { code ->
            val reason = answer[code.name.lineSafe()]?.unsupported
            if (!code.supported || reason == null) {
                code
            } else {
                changed = true
                code.copy(enabled = false, unsupported = reason)
            }
        }
        return next.takeIf { changed }
    }

    private fun geckoText(codes: List<CheatCode>): String? {
        if (codes.isEmpty()) return null
        return buildString {
            append(INI_SECTION).append('\n')
            codes.forEach { code ->
                append(INI_NAME_PREFIX).append(code.name.lineSafe()).append('\n')
                code.lines.forEach { append(it.trim()).append('\n') }
            }
        }
    }

    private fun codeOf(json: JSONObject): CheatCode {
        val unsupported = CheatUnsupported.fromKey(json.optStringOrNull(KEY_UNSUPPORTED))
        return CheatCode(
            name = json.getString(KEY_NAME),
            lines = json.optJSONArray(KEY_LINES).strings(),
            notes = json.optJSONArray(KEY_NOTES).strings(),
            enabled = unsupported == null && json.optBoolean(KEY_ENABLED, false),
            unsupported = unsupported,
            gct = json.optBoolean(KEY_GCT, false),
        )
    }

    private fun JSONObject.optStringOrNull(key: String): String? =
        if (isNull(key)) null else optString(key).takeIf { it.isNotEmpty() }

    private fun JSONArray?.strings(): List<String> = if (this == null) emptyList() else List(length()) { getString(it) }

    private fun String.lineSafe(): String = replace('\n', ' ').replace('\r', ' ').trim()
}
