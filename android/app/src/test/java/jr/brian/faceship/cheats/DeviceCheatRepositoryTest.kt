package jr.brian.faceship.cheats

import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class DeviceCheatRepositoryTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val home: File by lazy { temp.newFolder("home") }
    private val store: File by lazy { temp.newFolder("store") }

    /** What the fake picker's files hold, by URI, and the parse answer for each text. */
    private val files = mutableMapOf<String, PickedFile>()
    private val answers = mutableMapOf<String, String>()

    /** The GCT parse answer for each code name, and every GCT parse asked for: name and main.dol path. */
    private val gctAnswers = mutableMapOf<String, String>()
    private val gctParsed = mutableListOf<Pair<String, String>>()

    /** Every parse asked for: the text and the main.dol path passed with it. */
    private val parsed = mutableListOf<Pair<String, String>>()
    private var runsCheats: () -> Boolean? = { true }

    private val repository by lazy { newRepository() }

    private fun newRepository() = DeviceCheatRepository(
        home = { home },
        store = { store },
        readUri = { files.getValue(it) },
        parse = { text, mainDol ->
            parsed += text to mainDol
            answers[text]
        },
        parseGct = { bytes, name, mainDol ->
            assertTrue(CheatFiles.isGct(bytes))
            gctParsed += name to mainDol
            gctAnswers[name]
        },
        gctFallbackName = { FALLBACK_NAME },
        runsCheats = { runsCheats() },
        io = Dispatchers.Unconfined,
    )

    private val mainDol: File get() = File(home, "extracted/sys/main.dol")

    private fun installMainDol() {
        mainDol.parentFile!!.mkdirs()
        mainDol.writeBytes(ByteArray(32))
    }

    private val ini: File get() = File(home, "sb4-recomp/cheats/$GAME.ini")

    private fun installGame(id: String = GAME) {
        val boot = File(home, "extracted/sys/boot.bin")
        boot.parentFile!!.mkdirs()
        boot.writeBytes(id.toByteArray() + ByteArray(26))
    }

    private fun pick(uri: String, answer: String) {
        files[uri] = PickedFile(uri.toByteArray(), displayName = "codes.txt")
        answers[uri] = answer
    }

    private fun pickGct(uri: String, displayName: String?, vararg lines: String) {
        files[uri] = PickedFile(GCT_HEADER + ByteArray(8 * lines.size) + GCT_END, displayName)
        val name = CheatFiles.gctCodeName(displayName) ?: FALLBACK_NAME
        gctAnswers[name] = answer(null, codeJson(name, lines = lines.toList()))
    }

    @Test
    fun `no boot bin means no game`() = runTest {
        assertNull(repository.installedGameId().getOrThrow())
        installGame()
        assertEquals(GAME, repository.installedGameId().getOrThrow())
    }

    @Test
    fun `an import keeps codes off unless the file says on, and writes only those on`() = runTest {
        pick(FILE_A, answer(GAME, codeJson("Lives", enabled = "true"), codeJson("Jump"), codeJson("Asm", unsupported = "\"C2\"", enabled = "true")))
        val imported = repository.import(GAME, FILE_A).getOrThrow()
        assertEquals(3, imported.added)
        assertEquals(GAME, imported.fileGameId)
        assertEquals(listOf(true, false, false), imported.codes.map { it.enabled })
        assertEquals("[Gecko]\n\$Lives\n04001000 00000063\n", ini.readText())
        assertEquals("text is parsed as text", listOf(FILE_A to ""), parsed)
        assertTrue(gctParsed.isEmpty())
        assertFalse(imported.codes.any { it.gct })
    }

    @Test
    fun `toggles, removes and remove all keep the game's file in step`() = runTest {
        pick(FILE_A, answer(null, codeJson("Lives"), codeJson("Jump")))
        repository.import(GAME, FILE_A).getOrThrow()
        assertFalse("nothing on, no file", ini.exists())

        repository.setEnabled(GAME, "Jump", true).getOrThrow()
        assertEquals("[Gecko]\n\$Jump\n04001000 00000063\n", ini.readText())

        val left = repository.remove(GAME, "Jump").getOrThrow()
        assertEquals(listOf("Lives"), left.map { it.name })
        assertFalse(ini.exists())

        repository.setEnabled(GAME, "Lives", true).getOrThrow()
        assertTrue(ini.exists())
        repository.removeAll(GAME).getOrThrow()
        assertFalse(ini.exists())
        assertTrue(repository.codes(GAME).getOrThrow().isEmpty())
    }

    @Test
    fun `a second import merges by name and the list survives a new repository`() = runTest {
        pick(FILE_A, answer(null, codeJson("Lives"), codeJson("Jump")))
        pick(FILE_B, answer("SB4P01", codeJson("Jump", line = "04002000 00000001"), codeJson("Star")))
        repository.import(GAME, FILE_A).getOrThrow()
        repository.setEnabled(GAME, "Jump", true).getOrThrow()
        val merged = repository.import(GAME, FILE_B).getOrThrow()
        assertEquals("SB4P01", merged.fileGameId)
        assertEquals(listOf("Lives", "Jump", "Star"), merged.codes.map { it.name })
        assertEquals(listOf("04002000 00000001"), merged.codes[1].lines)

        assertEquals(merged.codes, newRepository().codes(GAME).getOrThrow())
        assertEquals("[Gecko]\n\$Jump\n04002000 00000001\n", ini.readText())
    }

    @Test
    fun `a file with no codes changes nothing, and a parse error is a failure`() = runTest {
        pick(FILE_A, answer(null))
        assertEquals(0, repository.import(GAME, FILE_A).getOrThrow().added)
        assertFalse(File(store, "$GAME.json").exists())
        pick(FILE_B, """{"error": "not a code file"}""")
        assertEquals("not a code file", repository.import(GAME, FILE_B).exceptionOrNull()?.message)
    }

    @Test
    fun `the game's file is written again when the codes are read`() = runTest {
        pick(FILE_A, answer(null, codeJson("Lives", enabled = "true")))
        repository.import(GAME, FILE_A).getOrThrow()
        ini.delete()
        repository.codes(GAME).getOrThrow()
        assertTrue(ini.exists())
        installGame()
        assertEquals(ini, CheatFiles.launchFile(home))
    }

    @Test
    fun `an import passes the game's program when it is there`() = runTest {
        pick(FILE_A, answer(null, codeJson("Lives")))
        repository.import(GAME, FILE_A).getOrThrow()
        assertEquals(FILE_A to "", parsed.last())
        installMainDol()
        repository.import(GAME, FILE_A).getOrThrow()
        assertEquals(FILE_A to mainDol.absolutePath, parsed.last())
    }

    @Test
    fun `stored codes are checked again against the program once, and one that patches it is turned off`() = runTest {
        pick(FILE_A, answer(null, codeJson("Lives", enabled = "true"), codeJson("Spin", line = "04002000 60000000", enabled = "true")))
        repository.import(GAME, FILE_A).getOrThrow()
        assertEquals("before main.dol there is nothing to check against", 1, parsed.size)
        repository.codes(GAME).getOrThrow()
        assertEquals(1, parsed.size)

        installMainDol()
        val stored = "[Gecko]\n\$Lives\n04001000 00000063\n\$Spin\n04002000 60000000\n"
        answers[stored] = answer(null, codeJson("Lives"), codeJson("Spin", line = "04002000 60000000", unsupported = "\"program\""))
        val codes = repository.codes(GAME).getOrThrow()
        assertEquals(stored to mainDol.absolutePath, parsed.last())
        assertEquals(listOf(null, CheatUnsupported.Program), codes.map { it.unsupported })
        assertEquals(listOf(true, false), codes.map { it.enabled })
        assertEquals("[Gecko]\n\$Lives\n04001000 00000063\n", ini.readText())

        val before = parsed.size
        assertEquals(codes, repository.codes(GAME).getOrThrow())
        assertEquals("checked once per program file", before, parsed.size)
        assertEquals("the change is saved", codes, newRepository().codes(GAME).getOrThrow())
    }

    @Test
    fun `a failed check keeps the stored codes and tries again`() = runTest {
        pick(FILE_A, answer(null, codeJson("Lives", enabled = "true")))
        repository.import(GAME, FILE_A).getOrThrow()
        installMainDol()
        val first = repository.codes(GAME).getOrThrow()
        assertEquals(listOf(true), first.map { it.enabled })
        val asked = parsed.size
        repository.codes(GAME).getOrThrow()
        assertEquals(asked + 1, parsed.size)
    }

    @Test
    fun `a GCT file is one code named after the file, parsed as bytes and never as text`() = runTest {
        pickGct(FILE_GCT, "Super Mario Galaxy 2.gct", "04001000 00000063", "04001004 00000001")
        val imported = repository.import(GAME, FILE_GCT).getOrThrow()
        assertEquals(1, imported.added)
        assertNull(imported.fileGameId)
        assertEquals(listOf("Super Mario Galaxy 2" to ""), gctParsed)
        assertTrue("no text parse", parsed.isEmpty())
        val code = imported.codes.single()
        assertEquals("Super Mario Galaxy 2", code.name)
        assertTrue(code.gct)
        assertEquals(listOf("04001000 00000063", "04001004 00000001"), code.lines)
        assertEquals("the flag is saved", imported.codes, newRepository().codes(GAME).getOrThrow())

        repository.setEnabled(GAME, code.name, true).getOrThrow()
        assertEquals("[Gecko]\n\$Super Mario Galaxy 2\n04001000 00000063\n04001004 00000001\n", ini.readText())
    }

    @Test
    fun `a GCT file with no name gets the fallback name`() = runTest {
        pickGct(FILE_GCT, null, "04001000 00000063")
        assertEquals(listOf(FALLBACK_NAME), repository.import(GAME, FILE_GCT).getOrThrow().codes.map { it.name })
    }

    @Test
    fun `importing the same GCT again replaces its one entry and keeps it on`() = runTest {
        pick(FILE_A, answer(null, codeJson("Lives")))
        repository.import(GAME, FILE_A).getOrThrow()
        pickGct(FILE_GCT, "SB4E01.gct", "04001000 00000063")
        repository.import(GAME, FILE_GCT).getOrThrow()
        repository.setEnabled(GAME, "SB4E01", true).getOrThrow()

        pickGct(FILE_GCT, "SB4E01.gct", "04002000 00000001", "04002004 00000002")
        val again = repository.import(GAME, FILE_GCT).getOrThrow()
        assertEquals(listOf("Lives", "SB4E01"), again.codes.map { it.name })
        assertEquals(listOf("04002000 00000001", "04002004 00000002"), again.codes[1].lines)
        assertTrue(again.codes[1].enabled)
        assertTrue(again.codes[1].gct)
    }

    @Test
    fun `a GCT error answer is a failure and changes nothing`() = runTest {
        files[FILE_GCT] = PickedFile(GCT_HEADER, "broken.gct")
        gctAnswers["broken"] = """{"error": "not a GCT file"}"""
        assertEquals("not a GCT file", repository.import(GAME, FILE_GCT).exceptionOrNull()?.message)
        assertFalse(File(store, "$GAME.json").exists())
    }

    @Test
    fun `a stored GCT entry is checked again as ordinary code lines and keeps its flag`() = runTest {
        pickGct(FILE_GCT, "SB4E01.gct", "04001000 00000063", "04002000 60000000")
        repository.import(GAME, FILE_GCT).getOrThrow()
        repository.setEnabled(GAME, "SB4E01", true).getOrThrow()
        installMainDol()
        val stored = "[Gecko]\n\$SB4E01\n04001000 00000063\n04002000 60000000\n"
        answers[stored] = answer(null, codeJson("SB4E01", lines = listOf("04001000 00000063", "04002000 60000000"), unsupported = "\"program\""))
        val code = repository.codes(GAME).getOrThrow().single()
        assertEquals(stored to mainDol.absolutePath, parsed.last())
        assertEquals(CheatUnsupported.Program, code.unsupported)
        assertFalse(code.enabled)
        assertTrue(code.gct)
    }

    @Test
    fun `the library check maps to ready, outdated or unknown`() = runTest {
        assertEquals(CheatsLibrary.Ready, repository.library())
        runsCheats = { false }
        assertEquals(CheatsLibrary.Outdated, repository.library())
        runsCheats = { null }
        assertEquals(CheatsLibrary.Unknown, repository.library())
        runsCheats = { throw SecurityException("no") }
        assertEquals(CheatsLibrary.Unknown, repository.library())
    }

    @Test
    fun `only real game ids name files`() = runTest {
        assertTrue(repository.codes("../x").isFailure)
    }

    private fun answer(gameId: String?, vararg codes: String): String =
        """{"gameId": ${gameId?.let { "\"$it\"" } ?: "null"}, "codes": [${codes.joinToString(",")}]}"""

    private fun codeJson(
        name: String,
        line: String = "04001000 00000063",
        enabled: String = "null",
        unsupported: String = "null",
        lines: List<String> = listOf(line),
    ): String {
        val lineJson = lines.joinToString(",") { "\"$it\"" }
        return """{"name": "$name", "notes": [], "lines": [$lineJson], "enabled": $enabled, "unsupported": $unsupported}"""
    }

    private companion object {
        const val GAME = "SB4E01"
        const val FILE_A = "content://a"
        const val FILE_B = "content://b"
        const val FILE_GCT = "content://gct"
        const val FALLBACK_NAME = "Codes from a GCT file"
        val GCT_HEADER = byteArrayOf(0x00, 0xD0.toByte(), 0xC0.toByte(), 0xDE.toByte(), 0x00, 0xD0.toByte(), 0xC0.toByte(), 0xDE.toByte())
        val GCT_END = byteArrayOf(0xF0.toByte(), 0, 0, 0, 0, 0, 0, 0)
    }
}
