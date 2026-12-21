package jr.brian.faceship.drivers

import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.EGLDisplay
import android.opengl.GLES20
import android.util.Log
import androidx.compose.runtime.Immutable
import javax.inject.Inject
import javax.inject.Singleton

/** The device's own GPU driver as its OpenGL ES side names itself (GL_VENDOR, GL_RENDERER). */
@Immutable
data class SystemGpu(val vendor: String, val renderer: String) {
    /** The Adreno model, like 740 from "Adreno (TM) 740"; null for any other GPU. */
    val adrenoModel: Int?
        get() = ADRENO.find(renderer)?.groupValues?.get(1)?.toIntOrNull()

    /** Qualcomm's own driver, not Mesa's (freedreno or Turnip) on a custom system. */
    val qualcommDriver: Boolean
        get() = vendor.contains(QUALCOMM, ignoreCase = true)

    /**
     * Qualcomm's driver on an Adreno 7xx: on the AYN Thor (Adreno 740) it loses the GPU a few
     * seconds into the game every time, whatever the render settings (T92), and Turnip doesn't.
     */
    val losesGpuInGame: Boolean
        get() = qualcommDriver && adrenoModel in ADRENO_7XX

    private companion object {
        const val QUALCOMM = "Qualcomm"
        val ADRENO = Regex("""Adreno\D*(\d{3})""", RegexOption.IGNORE_CASE)
        val ADRENO_7XX = 700..799
    }
}

/** Learns the system GPU driver without starting the game. */
fun interface GpuProbe {
    /** Blocking; called on the IO dispatcher. Null when the driver can't be asked. */
    fun systemGpu(): SystemGpu?
}

/**
 * Asks the system's OpenGL ES driver through a 1x1 pbuffer context, once per process. On a stock
 * Qualcomm system the Vulkan and GL drivers ship together from Qualcomm, so GL_VENDOR names the
 * Vulkan driver the game would get too; Turnip only ever comes in through the driver store.
 */
@Singleton
class EglGpuProbe @Inject constructor() : GpuProbe {

    private val gpu: SystemGpu? by lazy { probe() }

    override fun systemGpu(): SystemGpu? = gpu

    private fun probe(): SystemGpu? = try {
        val display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
        val version = IntArray(2)
        if (display == EGL14.EGL_NO_DISPLAY || !EGL14.eglInitialize(display, version, 0, version, 1)) {
            null
        } else {
            // No eglTerminate: the default display is shared with the UI's own renderer.
            readStrings(display)
        }
    } catch (e: RuntimeException) {
        Log.w(TAG, "system GPU driver can't be asked", e)
        null
    }

    private fun readStrings(display: EGLDisplay): SystemGpu? {
        val configs = arrayOfNulls<EGLConfig>(1)
        val count = IntArray(1)
        val wanted = intArrayOf(
            EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT,
            EGL14.EGL_SURFACE_TYPE, EGL14.EGL_PBUFFER_BIT,
            EGL14.EGL_NONE,
        )
        if (!EGL14.eglChooseConfig(display, wanted, 0, configs, 0, 1, count, 0) || count[0] == 0) return null
        val config = configs[0] ?: return null
        val contextAttribs = intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, GLES_VERSION, EGL14.EGL_NONE)
        val context = EGL14.eglCreateContext(display, config, EGL14.EGL_NO_CONTEXT, contextAttribs, 0)
        if (context == EGL14.EGL_NO_CONTEXT) return null
        val size = intArrayOf(EGL14.EGL_WIDTH, 1, EGL14.EGL_HEIGHT, 1, EGL14.EGL_NONE)
        val surface = EGL14.eglCreatePbufferSurface(display, config, size, 0)
        try {
            if (surface == EGL14.EGL_NO_SURFACE || !EGL14.eglMakeCurrent(display, surface, surface, context)) return null
            val vendor = GLES20.glGetString(GLES20.GL_VENDOR) ?: return null
            val renderer = GLES20.glGetString(GLES20.GL_RENDERER) ?: return null
            return SystemGpu(vendor = vendor, renderer = renderer)
        } finally {
            EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT)
            if (surface != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, surface)
            EGL14.eglDestroyContext(display, context)
        }
    }

    private companion object {
        const val TAG = "FaceShip"
        const val GLES_VERSION = 2
    }
}
