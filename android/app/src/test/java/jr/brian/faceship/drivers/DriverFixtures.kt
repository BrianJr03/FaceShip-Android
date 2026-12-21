package jr.brian.faceship.drivers

import java.io.ByteArrayOutputStream
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import jr.brian.faceship.game.syntheticElf

const val TURNIP_LIBRARY = "libvulkan_freedreno.so"

/** A stand-in driver library: an arm64 ELF header and [padding] bytes to tell copies apart. */
fun driverLibrary(padding: Int = 0): ByteArray = syntheticElf(emptyList(), padding = padding)

/** An AdrenoTools package in [dir]: meta.json naming [libraryName], and [library] under [fileName]. */
fun writePackage(
    dir: File,
    name: String = "Mesa Turnip 25.1.0",
    libraryName: String = TURNIP_LIBRARY,
    library: ByteArray? = driverLibrary(),
    fileName: String = libraryName,
    driverVersion: String? = "25.1.0",
): File {
    dir.mkdirs()
    val version = driverVersion?.let { ""","driverVersion":"$it"""" }.orEmpty()
    File(dir, "meta.json").writeText("""{"name":"$name","libraryName":"$libraryName"$version,"packageVersion":"1"}""")
    if (library != null) File(dir, fileName).writeBytes(library)
    return dir
}

/** meta.json naming [libraryName], as an AdrenoTools package carries it. */
fun metaJson(name: String = "Mesa Turnip 25.1.0", libraryName: String = TURNIP_LIBRARY): ByteArray =
    """{"name":"$name","libraryName":"$libraryName","driverVersion":"25.1.0","packageVersion":"1"}""".toByteArray()

/** A zip of [entries] in order; a name ending in `/` is a folder. */
fun zipOf(vararg entries: Pair<String, ByteArray>): ByteArray {
    val bytes = ByteArrayOutputStream()
    ZipOutputStream(bytes).use { zip ->
        entries.forEach { (name, data) ->
            zip.putNextEntry(ZipEntry(name))
            zip.write(data)
            zip.closeEntry()
        }
    }
    return bytes.toByteArray()
}

/** A driver zip as the release pages publish one: meta.json and its library, at the root or in [folder]. */
fun driverZip(folder: String = "", library: ByteArray = driverLibrary(), name: String = "Mesa Turnip 25.1.0"): ByteArray =
    zipOf("${folder}meta.json" to metaJson(name), "$folder$TURNIP_LIBRARY" to library)
