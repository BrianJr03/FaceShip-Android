package jr.brian.faceship.mods

/** A folder of the mods folder laid out as an SD card for Riivolution. */
data class ModInfo(
    val name: String,
    /** The XML files in its `riivolution` folder. */
    val xmls: List<String>,
)

/** What the Rust side answered with `{"error": "..."}`, or an answer it could not give. */
class ModBridgeException(message: String, cause: Throwable? = null) : Exception(message, cause)
