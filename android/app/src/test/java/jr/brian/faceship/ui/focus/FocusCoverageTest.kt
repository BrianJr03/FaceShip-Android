package jr.brian.faceship.ui.focus

import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Keeps every gamepad focus target scrolling itself fully into view ([bringIntoViewOnFocus]), so
 * D-pad focus on the first or last item of any list shows it whole, clear of the system bars. It
 * scans the app's sources, so it fails the unit tests (and the build check) when a new control
 * skips the rule:
 *
 * - [focusControl] applies [bringIntoViewOnFocus]; every gamepad control goes through it (the Fs
 *   buttons, rows, chips, tiles and `deckControl`).
 * - A raw `.focusable(` has [bringIntoViewOnFocus] earlier in its modifier chain, unless it is in
 *   [RAW_FOCUSABLE_ALLOWED] with the reason.
 * - A text field has [bringIntoViewOnFocus] in its modifier.
 * - `clickable`, `selectable` and `toggleable` are touch only (`focusProperties { canFocus = false }`
 *   right before them), since once the D-pad leaves touch mode they would take focus themselves.
 * - Material's own focusable controls (Button, Checkbox, Slider...) are not used; use the Fs ones.
 */
class FocusCoverageTest {

    private val sources: List<Pair<String, List<String>>> by lazy {
        val root = listOf(File("src/main/java"), File("app/src/main/java")).first { it.isDirectory }
        root.walkTopDown()
            .filter { it.isFile && it.extension == "kt" }
            .map { it.relativeTo(root).path to it.readLines() }
            .toList()
    }

    @Test
    fun `focusControl brings its control into view`() {
        val (_, lines) = sources.single { it.first.endsWith("ui/focus/FocusControl.kt") }
        val body = lines.dropWhile { "fun Modifier.focusControl(" !in it }
        assertTrue("focusControl must apply bringIntoViewOnFocus()", body.any { "bringIntoViewOnFocus()" in it })
    }

    @Test
    fun `raw focusables bring themselves into view`() {
        val misses = sources.flatMap { (path, lines) ->
            if (path.endsWith("ui/focus/FocusControl.kt") || path in RAW_FOCUSABLE_ALLOWED) return@flatMap emptyList()
            lines.indices.filter { ".focusable(" in lines[it] }
                .filterNot { i -> chainBefore(lines, i).any { "bringIntoViewOnFocus(" in it } }
                .map { "$path:${it + 1}" }
        }
        assertTrue("Add bringIntoViewOnFocus() (or use focusControl) at: $misses", misses.isEmpty())
    }

    @Test
    fun `text fields bring themselves into view`() {
        val misses = sources.flatMap { (path, lines) ->
            lines.indices.filter { TEXT_FIELD.containsMatchIn(lines[it]) && !lines[it].trimStart().startsWith("import") }
                .filterNot { i -> callBody(lines, i).any { "bringIntoViewOnFocus(" in it } }
                .map { "$path:${it + 1}" }
        }
        assertTrue("Add bringIntoViewOnFocus() to the text field at: $misses", misses.isEmpty())
    }

    @Test
    fun `clickables are touch only so gamepad focus goes through focusControl`() {
        val misses = sources.flatMap { (path, lines) ->
            lines.indices.filter { i -> TOUCH.containsMatchIn(lines[i]) && !lines[i].trimStart().startsWith("import") }
                .filterNot { i -> chainBefore(lines, i).take(TOUCH_LOOKBACK).any { "canFocus = false" in it } }
                .map { "$path:${it + 1}" }
        }
        assertTrue("Put focusProperties { canFocus = false } before (and focusControl for gamepad) at: $misses", misses.isEmpty())
    }

    @Test
    fun `no Material focusable controls`() {
        val misses = sources.flatMap { (path, lines) ->
            lines.indices.filter { MATERIAL_CONTROL.containsMatchIn(lines[it]) && !lines[it].trimStart().startsWith("import") }
                .map { "$path:${it + 1}" }
        }
        assertTrue("Use FsButton, FsIconButton or FsSwitchRow instead at: $misses", misses.isEmpty())
    }

    /** The lines of the modifier chain before line [i], nearest first, up to its start. */
    private fun chainBefore(lines: List<String>, i: Int): List<String> {
        val out = mutableListOf(lines[i])
        var j = i - 1
        while (j >= 0 && out.size < CHAIN_LOOKBACK) {
            val line = lines[j]
            out += line
            if ("Modifier" in line || "modifier" in line || "composed {" in line) break
            j--
        }
        return out
    }

    /** The lines from [i] to the close of the call that opens there. */
    private fun callBody(lines: List<String>, i: Int): List<String> {
        var depth = 0
        var started = false
        val out = mutableListOf<String>()
        for (line in lines.drop(i)) {
            out += line
            line.forEach { c ->
                if (c == '(') {
                    depth++
                    started = true
                } else if (c == ')') {
                    depth--
                }
            }
            if (started && depth <= 0) break
        }
        return out
    }

    private companion object {
        const val CHAIN_LOOKBACK = 20
        const val TOUCH_LOOKBACK = 4

        /** File to why its raw focusable needs no bring-into-view. */
        val RAW_FOCUSABLE_ALLOWED = mapOf(
            "jr/brian/faceship/home/CrashReportDialog.kt" to "the focusable is the report's own scroll viewport, not an item in one",
        ).keys

        val TEXT_FIELD = Regex("""\b(BasicTextField|TextField|OutlinedTextField)\(""")
        val TOUCH = Regex("""\.(clickable|selectable|toggleable|triStateToggleable|combinedClickable)\(""")
        val MATERIAL_CONTROL = Regex(
            """(?<![\w.])(Button|TextButton|OutlinedButton|ElevatedButton|FilledTonalButton|IconButton|""" +
                """FloatingActionButton|Checkbox|RadioButton|Slider)\(""",
        )
    }
}
