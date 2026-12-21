package jr.brian.faceship.drivers

import java.io.File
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
