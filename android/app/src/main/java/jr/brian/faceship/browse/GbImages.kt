package jr.brian.faceship.browse

import coil3.ImageLoader
import coil3.PlatformContext
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import java.io.IOException
import java.net.URI
import okhttp3.Interceptor
import okhttp3.OkHttpClient

/** Pictures come from GameBanana's image host over https only, redirects included. */
object GbImages {
    const val HOST = "images.gamebanana.com"
    private const val SCHEME = "https"

    /** [url] when it is on [HOST] over https, else null (nothing is loaded). */
    fun allowed(url: String?): String? {
        if (url.isNullOrBlank()) return null
        val uri = runCatching { URI(url) }.getOrNull() ?: return null
        return url.takeIf { uri.scheme == SCHEME && uri.host == HOST }
    }

    fun imageLoader(context: PlatformContext): ImageLoader {
        val client = OkHttpClient.Builder().addNetworkInterceptor(HostGuard).build()
        return ImageLoader.Builder(context)
            .components { add(OkHttpNetworkFetcherFactory(callFactory = { client })) }
            .build()
    }

    private object HostGuard : Interceptor {
        override fun intercept(chain: Interceptor.Chain) = chain.request().url.let { url ->
            if (!url.isHttps || url.host != HOST) throw IOException("image host not allowed: ${url.host}")
            chain.proceed(chain.request())
        }
    }
}
