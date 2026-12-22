package jr.brian.faceship.touch

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchLayoutStoreTest {

    private val layouts = TouchLayouts(
        mapOf(
            TouchBucket.Phone to mapOf(
                TouchPart.RT to TouchPlacement(0.9f, 0.3f, 0.25f, 0.18f),
                TouchPart.L3 to TouchPlacement(0.4f, 0.5f, 0.2f, 0.2f, hidden = true),
            ),
            TouchBucket.Large to mapOf(TouchPart.LeftStick to TouchPlacement(0.1f, 0.8f, 0.4f, 0.35f)),
        ),
    )

    @Test
    fun `layouts come back as they were saved`() {
        assertEquals(layouts, TouchLayoutCodec.decode(TouchLayoutCodec.encode(layouts)))
        assertEquals(TouchLayouts(), TouchLayoutCodec.decode(TouchLayoutCodec.encode(TouchLayouts())))
    }

    @Test
    fun `another version, broken JSON and unknown or bad entries are left out`() {
        val other = TouchLayoutCodec.encode(layouts).replace("\"version\":1", "\"version\":2")
        assertEquals(TouchLayouts(), TouchLayoutCodec.decode(other))
        assertEquals(TouchLayouts(), TouchLayoutCodec.decode("{not json"))
        val mixed = """
            {"version":1,"buckets":{
              "phone":{"rt":{"x":0.5,"y":0.5,"width":0.2,"height":0.2},"z":{"x":0.1,"y":0.1,"width":0.2,"height":0.2},
                       "a":{"x":"left","y":0.1,"width":0.2,"height":0.2},"b":{"x":0.1,"y":0.1,"width":0,"height":0.2}},
              "watch":{"rt":{"x":0.5,"y":0.5,"width":0.2,"height":0.2}}}}
        """.trimIndent()
        assertEquals(
            TouchLayouts(mapOf(TouchBucket.Phone to mapOf(TouchPart.RT to TouchPlacement(0.5f, 0.5f, 0.2f, 0.2f)))),
            TouchLayoutCodec.decode(mixed),
        )
    }

    @Test
    fun `the store saves whole and reads back, and a missing file is no layouts`() {
        val dir = Files.createTempDirectory("touch").toFile()
        try {
            val store = TouchLayoutStore(File(dir, TouchLayoutStore.FILE_NAME))
            assertEquals(TouchLayouts(), store.load())
            assertTrue(store.save(layouts))
            assertEquals(layouts, store.load())
            assertEquals(listOf(TouchLayoutStore.FILE_NAME), dir.list()?.toList())
        } finally {
            dir.deleteRecursively()
        }
    }
}
