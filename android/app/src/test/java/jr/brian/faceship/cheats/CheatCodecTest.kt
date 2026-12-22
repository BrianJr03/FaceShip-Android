package jr.brian.faceship.cheats

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class CheatCodecTest {

    @Test
    fun `the parse answer maps every field and keeps on only what the file turned on`() {
        val parsed = CheatCodec.parseAnswer(
            """
            {"gameId": "SB4E01", "codes": [
              {"name": "Lives", "notes": ["Keeps lives at 99"], "lines": ["04001000 00000063"], "enabled": true, "unsupported": null},
              {"name": "Jump", "notes": [], "lines": ["20001000 00000001"], "enabled": null, "unsupported": null},
              {"name": "Asm", "notes": [], "lines": ["C2001000 00000001"], "enabled": true, "unsupported": "c2"},
              {"name": "Fill", "notes": [], "lines": [], "enabled": false, "unsupported": "fill"},
              {"name": "Cut", "notes": [], "lines": ["04001000"], "enabled": null, "unsupported": "truncated"},
              {"name": "Spin", "notes": [], "lines": ["04002000 60000000"], "enabled": true, "unsupported": "program"}
            ]}
            """.trimIndent(),
        )
        assertEquals("SB4E01", parsed.gameId)
        assertEquals(listOf("Lives", "Jump", "Asm", "Fill", "Cut", "Spin"), parsed.codes.map { it.name })
        val lives = parsed.codes[0]
        assertEquals(listOf("Keeps lives at 99"), lives.notes)
        assertEquals(listOf("04001000 00000063"), lives.lines)
        assertTrue(lives.enabled)
        assertFalse(parsed.codes[1].enabled)
        assertEquals(CheatUnsupported.CodeType("C2"), parsed.codes[2].unsupported)
        assertFalse("unsupported codes are never on", parsed.codes[2].enabled)
        assertEquals(CheatUnsupported.Fill, parsed.codes[3].unsupported)
        assertEquals(CheatUnsupported.Truncated, parsed.codes[4].unsupported)
        assertEquals(CheatUnsupported.Program, parsed.codes[5].unsupported)
        assertFalse(parsed.codes[5].enabled)
    }

    @Test
    fun `a code list without a game ID parses with none`() {
        val parsed = CheatCodec.parseAnswer("""{"gameId": null, "codes": []}""")
        assertNull(parsed.gameId)
        assertTrue(parsed.codes.isEmpty())
    }

    @Test
    fun `the rust side's error and a missing answer fail with a reason`() {
        val error = assertThrows(CheatParseException::class.java) { CheatCodec.parseAnswer("""{"error": "not text"}""") }
        assertEquals("not text", error.message)
        assertThrows(CheatParseException::class.java) { CheatCodec.parseAnswer(null) }
        assertThrows(CheatParseException::class.java) { CheatCodec.parseAnswer("not json") }
    }

    @Test
    fun `the saved list reads back the same`() {
        val codes = listOf(
            code("Lives", enabled = true, notes = listOf("note")),
            code("Asm", unsupported = CheatUnsupported.CodeType("C2")),
            code("Fill", unsupported = CheatUnsupported.Fill),
            code("Odd", unsupported = CheatUnsupported.Other("something")),
            code("Spin", unsupported = CheatUnsupported.Program),
        )
        assertEquals(codes, CheatCodec.decodeStore(CheatCodec.encodeStore(codes)))
    }

    @Test
    fun `merging replaces same-named codes in place and appends new ones`() {
        val current = listOf(code("A", line = "04000000 00000001", enabled = true), code("B"), code("C", enabled = true))
        val imported = listOf(code("B", line = "04000000 00000002"), code("D"), code("A", line = "04000000 00000003"))
        val merged = CheatCodec.merge(current, imported)
        assertEquals(listOf("A", "B", "C", "D"), merged.map { it.name })
        assertEquals(listOf("04000000 00000003"), merged[0].lines)
        assertTrue("a replaced code keeps being on", merged[0].enabled)
        assertEquals(listOf("04000000 00000002"), merged[1].lines)
        assertFalse(merged[1].enabled)
        assertFalse("new codes start off", merged[3].enabled)
    }

    @Test
    fun `merging turns on what the file says and never an unsupported code`() {
        val merged = CheatCodec.merge(
            listOf(code("A", enabled = true)),
            listOf(code("B", enabled = true), code("A", unsupported = CheatUnsupported.Fill)),
        )
        assertTrue(merged.first { it.name == "B" }.enabled)
        assertFalse(merged.first { it.name == "A" }.enabled)
    }

    @Test
    fun `the ini has only the codes that are on and can run`() {
        val ini = CheatCodec.iniText(
            listOf(
                CheatCode("Lives", lines = listOf("04001000 00000063", "04001004 00000001"), notes = listOf("n"), enabled = true),
                code("Off"),
                CheatCode("Asm", lines = listOf("C2001000 00000001"), enabled = true, unsupported = CheatUnsupported.CodeType("C2")),
                code("Jump", line = "20001000 00000001", enabled = true),
            ),
        )
        assertEquals(
            "[Gecko]\n\$Lives\n04001000 00000063\n04001004 00000001\n\$Jump\n20001000 00000001\n",
            ini,
        )
    }

    @Test
    fun `no ini when nothing is on`() {
        assertNull(CheatCodec.iniText(emptyList()))
        assertNull(CheatCodec.iniText(listOf(code("Off"))))
    }

    @Test
    fun `a recheck sends the supported codes in one file and marks what can no longer run`() {
        val stored = listOf(
            code("Lives", enabled = true),
            code("Fill", unsupported = CheatUnsupported.Fill),
            code("Spin", line = "04002000 60000000", enabled = true),
        )
        var sent: String? = null
        val next = CheatCodec.recheck(stored) { text ->
            sent = text
            """{"gameId": null, "codes": [
              {"name": "Lives", "notes": [], "lines": ["04001000 00000001"], "enabled": null, "unsupported": null},
              {"name": "Spin", "notes": [], "lines": ["04002000 60000000"], "enabled": null, "unsupported": "program"}
            ]}"""
        }
        assertEquals("[Gecko]\n\$Lives\n04001000 00000001\n\$Spin\n04002000 60000000\n", sent)
        assertEquals(listOf(null, CheatUnsupported.Fill, CheatUnsupported.Program), next?.map { it.unsupported })
        assertEquals(listOf(true, false, false), next?.map { it.enabled })
    }

    @Test
    fun `a recheck that finds nothing new changes nothing`() {
        val stored = listOf(code("Lives", enabled = true))
        assertNull(CheatCodec.recheck(stored) { """{"codes": [{"name": "Lives", "lines": [], "unsupported": null}]}""" })
        assertNull("no supported codes, no parse", CheatCodec.recheck(listOf(code("Fill", unsupported = CheatUnsupported.Fill))) { error("parsed") })
        assertThrows(CheatParseException::class.java) { CheatCodec.recheck(stored) { null } }
    }

    @Test
    fun `game ids come from the first six bytes when they are one`() {
        assertEquals("SB4E01", CheatFiles.gameIdOf("SB4E01rest".toByteArray()))
        assertNull(CheatFiles.gameIdOf("SB4".toByteArray()))
        assertNull(CheatFiles.gameIdOf(byteArrayOf(0, 1, 2, 3, 4, 5)))
    }

    @Test
    fun `a GCT file is told by its header`() {
        val header = byteArrayOf(0x00, 0xD0.toByte(), 0xC0.toByte(), 0xDE.toByte(), 0x00, 0xD0.toByte(), 0xC0.toByte(), 0xDE.toByte())
        assertTrue(CheatFiles.isGct(header + byteArrayOf(0x04, 0x00)))
        assertTrue(CheatFiles.isGct(header))
        assertFalse("too short", CheatFiles.isGct(header.copyOf(7)))
        assertFalse("text", CheatFiles.isGct("SB4E01\n\n\$Lives\n04001000 00000063\n".toByteArray()))
        assertFalse("one header word", CheatFiles.isGct(header.copyOf(4) + "abcd".toByteArray()))
        assertFalse(CheatFiles.isGct(ByteArray(0)))
    }

    @Test
    fun `a GCT code is named after the file without its extension`() {
        assertEquals("Super Mario Galaxy 2", CheatFiles.gctCodeName("Super Mario Galaxy 2.gct"))
        assertEquals("SB4E01", CheatFiles.gctCodeName("SB4E01.GCT"))
        assertEquals("codes.v2", CheatFiles.gctCodeName("codes.v2.gct"))
        assertEquals("codes", CheatFiles.gctCodeName("  codes  "))
        assertEquals(".gct", CheatFiles.gctCodeName(".gct"))
        assertEquals("a b", CheatFiles.gctCodeName("a\nb.gct"))
        assertNull(CheatFiles.gctCodeName(null))
        assertNull(CheatFiles.gctCodeName(" "))
    }

    @Test
    fun `the GCT flag is saved and read back, and old lists read as not GCT`() {
        val codes = listOf(code("Lives"), code("SB4E01").copy(gct = true))
        assertEquals(codes, CheatCodec.decodeStore(CheatCodec.encodeStore(codes)))
        assertFalse(CheatCodec.decodeStore("""{"codes": [{"name": "A", "lines": []}]}""").single().gct)
    }

    private fun code(
        name: String,
        line: String = "04001000 00000001",
        enabled: Boolean = false,
        notes: List<String> = emptyList(),
        unsupported: CheatUnsupported? = null,
    ) = CheatCode(name = name, lines = listOf(line), notes = notes, enabled = enabled, unsupported = unsupported)
}
