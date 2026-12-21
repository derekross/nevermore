package app.nevermore

import android.graphics.Bitmap
import android.media.MediaDataSource
import android.media.MediaMetadataRetriever
import android.os.Build
import coil3.ImageLoader
import coil3.decode.DataSource
import coil3.decode.ImageSource
import coil3.fetch.FetchResult
import coil3.fetch.Fetcher
import coil3.fetch.SourceFetchResult
import coil3.key.Keyer
import coil3.request.Options
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import okhttp3.OkHttpClient
import okhttp3.Request
import okio.Buffer

/**
 * A video's first frame, as a picture to load. Asking for one contacts the
 * video's server, so only do it where the author's media loads by itself.
 */
data class FirstFrame(val url: String) {
    companion object {
        /** A stream has no first frame to speak of. */
        fun of(url: String): FirstFrame? =
            if (url.substringBefore('?').substringBefore('#').endsWith(".m3u8", ignoreCase = true)) null else FirstFrame(url)
    }
}

/** Names a frame in the picture cache's memory. */
class FirstFrameKeyer : Keyer<FirstFrame> {
    override fun key(data: FirstFrame, options: Options) = "first-frame:${data.url}"
}

/**
 * Reads just enough of the video to draw its first frame, and keeps the
 * frame in the picture cache, so it is fetched once.
 */
class FirstFrameFetcher(private val data: FirstFrame, private val options: Options, private val loader: ImageLoader, private val web: OkHttpClient) : Fetcher {
    override suspend fun fetch(): FetchResult? {
        val key = "first-frame:${data.url}"
        val disk = loader.diskCache
        disk?.openSnapshot(key)?.let { kept ->
            return SourceFetchResult(ImageSource(kept.data, disk.fileSystem, key, kept), "image/jpeg", DataSource.DISK)
        }
        val jpeg = few.withPermit { runInterruptible(Dispatchers.IO) { draw() } }
        disk?.openEditor(key)?.let { editor ->
            try {
                disk.fileSystem.write(editor.data) { write(jpeg) }
                editor.commit()
            } catch (_: IOException) {
                runCatching { editor.abort() }
            }
        }
        return SourceFetchResult(ImageSource(Buffer().write(jpeg), options.fileSystem), "image/jpeg", DataSource.NETWORK)
    }

    private fun draw(): ByteArray {
        val retriever = MediaMetadataRetriever()
        try {
            Ranges(data.url, web).use { source ->
                retriever.setDataSource(source)
                val frame = (
                    if (Build.VERSION.SDK_INT >= 27) retriever.getScaledFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, LARGEST, LARGEST)
                    else retriever.getFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                    ) ?: throw IOException("no frame in this video")
                return Buffer().also { frame.compress(Bitmap.CompressFormat.JPEG, 85, it.outputStream()) }.readByteArray()
            }
        } catch (e: RuntimeException) {
            // What the retriever throws for a video it can't read.
            throw IOException("couldn't read this video", e)
        } finally {
            retriever.release()
        }
    }

    class Factory(private val web: OkHttpClient) : Fetcher.Factory<FirstFrame> {
        override fun create(data: FirstFrame, options: Options, imageLoader: ImageLoader) = FirstFrameFetcher(data, options, imageLoader, web)
    }

    private companion object {
        /** The frame's longer side, at most. */
        const val LARGEST = 1080
        /** Few at once: each holds one of the phone's video decoders. */
        val few = Semaphore(2)
    }
}

/**
 * A video on a server, read in pieces as they're asked for. A server that
 * only sends whole files is refused: a preview isn't worth a whole video.
 */
private class Ranges(private val url: String, private val web: OkHttpClient) : MediaDataSource() {
    private val pieces = HashMap<Long, ByteArray>()
    private var total = -1L

    @Synchronized
    override fun getSize(): Long {
        if (total < 0) piece(0)
        return total
    }

    @Synchronized
    override fun readAt(position: Long, buffer: ByteArray, offset: Int, size: Int): Int {
        if (size == 0) return 0
        val bytes = piece(position / PIECE)
        val from = (position % PIECE).toInt()
        if (position >= total || from >= bytes.size) return -1
        // Less than was asked for is fine: the rest is asked for next.
        val n = minOf(size, bytes.size - from)
        bytes.copyInto(buffer, offset, from, from + n)
        return n
    }

    private fun piece(index: Long): ByteArray {
        pieces[index]?.let { return it }
        val start = index * PIECE
        if (total in 0..start) return ByteArray(0)
        if (pieces.size >= MOST) throw IOException("too much to read for a preview")
        val request = Request.Builder().url(url).header("Range", "bytes=$start-${start + PIECE - 1}").build()
        web.newCall(request).execute().use { answer ->
            if (answer.code != 206) throw IOException("the server doesn't send parts of files (${answer.code})")
            total = answer.header("Content-Range")?.substringAfterLast('/')?.toLongOrNull() ?: throw IOException("the server doesn't say how long the video is")
            val source = (answer.body ?: throw IOException("the server sent nothing")).source()
            // Never more than was asked for, whatever the server sends.
            source.request(PIECE)
            val bytes = source.buffer.readByteArray(minOf(PIECE, source.buffer.size))
            pieces[index] = bytes
            return bytes
        }
    }

    override fun close() = pieces.clear()

    private companion object {
        const val PIECE = 256L * 1024
        /** 8 MB in all. */
        const val MOST = 32
    }
}
