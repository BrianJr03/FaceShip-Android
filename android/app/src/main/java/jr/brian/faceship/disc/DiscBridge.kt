package jr.brian.faceship.disc

/**
 * JNI to libfaceship_front.so (android/front `disc.rs`, upstream's sb4-disc). Every call that
 * takes [fd] takes it over and closes it: pass a descriptor detached from its
 * ParcelFileDescriptor. Answers JSON, `{"error", "problem"}` when it fails. Call off the main
 * thread, through [DiscExtraction].
 */
internal object DiscBridge {

    init {
        System.loadLibrary("faceship_front")
    }

    /** `{"gameId", "needsKey", "bytes"}`; [key] is the key file's bytes, or null. */
    @JvmStatic
    external fun inspect(fd: Int, key: ByteArray?): String?

    /** Blocks until done: `{"files", "bytes"}`. Followed with [progress], stopped with [cancel]. */
    @JvmStatic
    external fun extract(jobId: Long, fd: Int, key: ByteArray?, outDir: String): String?

    /** `{"done": files, "total": files}` */
    @JvmStatic
    external fun progress(jobId: Long): String?

    @JvmStatic
    external fun cancel(jobId: Long)
}

/** The native calls of [DiscBridge], apart so [DiscExtraction] can be tested without the library. */
interface DiscExtractor {
    fun inspect(fd: Int, key: ByteArray?): String?

    fun extract(jobId: Long, fd: Int, key: ByteArray?, outDir: String): String?

    fun progress(jobId: Long): String?

    fun cancel(jobId: Long)
}

internal object NativeDiscExtractor : DiscExtractor {
    override fun inspect(fd: Int, key: ByteArray?): String? = DiscBridge.inspect(fd, key)

    override fun extract(jobId: Long, fd: Int, key: ByteArray?, outDir: String): String? =
        DiscBridge.extract(jobId, fd, key, outDir)

    override fun progress(jobId: Long): String? = DiscBridge.progress(jobId)

    override fun cancel(jobId: Long) = DiscBridge.cancel(jobId)
}
