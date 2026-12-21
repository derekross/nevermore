package app.nevermore

import androidx.compose.animation.core.animate
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.unit.Velocity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * The bar over a deck: it slides away as you scroll down, and comes back
 * when you scroll up or stop. It is drawn over the notes, which don't move
 * when it does, so your place in the text stays put.
 */
class HidingBar(private val scope: CoroutineScope) : NestedScrollConnection {
    /** The bar's height in pixels, once it has been laid out. */
    var height by mutableIntStateOf(0)

    /** How far it has slid up: 0 (all there) to -height (gone). */
    var offset by mutableFloatStateOf(0f)
        private set
    private var returning: Job? = null

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
        // Only what the list really moved: pulling at its end hides nothing.
        if (consumed.y != 0f) {
            returning?.cancel()
            offset = (offset + consumed.y).coerceIn(-height.toFloat(), 0f)
        }
        return Offset.Zero
    }

    /** The finger is up and the list has come to rest. */
    override suspend fun onPostFling(consumed: Velocity, available: Velocity): Velocity {
        // A moment's wait: one swipe after another doesn't make it flicker.
        show(after = 250)
        return Velocity.Zero
    }

    fun show(after: Long = 0) {
        returning?.cancel()
        if (offset == 0f) return
        returning = scope.launch {
            delay(after)
            animate(offset, 0f) { value, _ -> offset = value }
        }
    }
}
