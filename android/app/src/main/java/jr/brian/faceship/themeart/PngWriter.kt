package jr.brian.faceship.themeart

import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.io.File
import java.util.zip.CRC32
import java.util.zip.Deflater
import java.util.zip.DeflaterOutputStream

/**
 * Writes RGBA pixels as a PNG without android.graphics, so the same code runs in unit tests and
 * needs no premultiplied Bitmap round trip. Blocking.
 */
internal object PngWriter {
    private val SIGNATURE = byteArrayOf(0x89.toByte(), 'P'.code.toByte(), 'N'.code.toByte(), 'G'.code.toByte(), 0x0D, 0x0A, 0x1A, 0x0A)
    private const val BIT_DEPTH = 8
    private const val COLOR_RGBA = 6
    private const val BYTES_PER_PIXEL = 4
    private const val FILTER_NONE = 0

    fun write(file: File, pixels: ArtPixels) {
        DataOutputStream(file.outputStream().buffered()).use { out ->
            out.write(SIGNATURE)
            out.chunk("IHDR", header(pixels))
            out.chunk("IDAT", data(pixels))
            out.chunk("IEND", ByteArray(0))
        }
    }

    private fun header(pixels: ArtPixels): ByteArray {
        val bytes = ByteArrayOutputStream()
        DataOutputStream(bytes).use {
            it.writeInt(pixels.width)
            it.writeInt(pixels.height)
            it.writeByte(BIT_DEPTH)
            it.writeByte(COLOR_RGBA)
            it.writeByte(0)
            it.writeByte(0)
            it.writeByte(0)
        }
        return bytes.toByteArray()
    }

    private fun data(pixels: ArtPixels): ByteArray {
        val bytes = ByteArrayOutputStream()
        val row = pixels.width * BYTES_PER_PIXEL
        DeflaterOutputStream(bytes, Deflater(Deflater.BEST_SPEED)).use { zip ->
            for (y in 0 until pixels.height) {
                zip.write(FILTER_NONE)
                zip.write(pixels.rgba, y * row, row)
            }
        }
        return bytes.toByteArray()
    }

    private fun DataOutputStream.chunk(type: String, body: ByteArray) {
        val typeBytes = type.toByteArray(Charsets.US_ASCII)
        writeInt(body.size)
        write(typeBytes)
        write(body)
        val crc = CRC32()
        crc.update(typeBytes)
        crc.update(body)
        writeInt(crc.value.toInt())
    }
}
