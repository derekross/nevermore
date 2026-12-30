package app.nevermore

import androidx.compose.material3.DrawerState
import androidx.compose.material3.DrawerValue
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateListOf
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Decks
import uniffi.nm_mobile.ArticleText
import uniffi.nm_mobile.Draft
import uniffi.nm_mobile.Mobile
import uniffi.nm_mobile.NoteRef
import uniffi.nm_mobile.NoteRow
import uniffi.nm_mobile.Prefs
import uniffi.nm_mobile.Preview

/** What can be opened over the deck. */
sealed interface Screen {
    data class Thread(val id: String) : Screen
    data class Profile(val pubkey: String) : Screen
    data class Hashtag(val tag: String) : Screen
    data object Search : Screen
    data object Messages : Screen
    data object EditDecks : Screen
    /** Notes you started and kept for later. */
    data object Drafts : Screen
    /** Start an audio room. */
    data object NewRoom : Screen
    data object EditProfile : Screen
    /** Write an article; `edit`: the address of one of yours to edit. */
    data class WriteArticle(val edit: String = "", val body: String = "", val draft: ArticleText? = null) : Screen
    data class People(val pubkey: String, val followers: Boolean) : Screen
    /** A live stream or audio room: its address (30311:key:d) or link. */
    data class Stream(val address: String) : Screen
    /** An article: its id, address (30023:key:d) or link. */
    data class Article(val at: String) : Screen
    /** Settings, or one of its pages (relays, muted, media, wallet). */
    data class Settings(val page: String = "") : Screen
    /** Your web of trust, drawn. */
    data object Web : Screen
    data class Chat(val id: String, val name: String) : Screen
    /** A built-in column on its own (notifications, bookmarks). */
    data class Feed(val title: String, val feed: String) : Screen
    /** A new post, a reply to `to`, or a post quoting `quote`; `picture` is uploaded and attached. */
    data class Write(val to: NoteRef?, val quote: NoteRef? = null, val draft: Draft? = null, val picture: android.net.Uri? = null) : Screen
}

/** A note as the composer refers to it (answering or quoting it). */
fun NoteRow.ref() = NoteRef(id, pubkey, author, text, "")

/** A screen on the stack, with the column it shows kept while it's there. */
class Entry(val screen: Screen, core: Mobile) {
    val open = OpenColumns(core)
    /** A profile's tab, so coming back to it from a post finds it where it was. */
    var tab by mutableStateOf("notes")
}

/** The signed-in app: the core, and the stack of screens over the deck. */
class Session(
    val core: Mobile,
    val account: String,
    val signOut: () -> Unit,
    /** Switch to another account on this phone. */
    val switchTo: (String) -> Unit = {},
    /** Sign another account in, keeping this one. */
    val addAccount: () -> Unit = {},
) {
    /** The slide-out menu. */
    val drawer = DrawerState(DrawerValue.Closed)

    /** Your decks, and the one on screen. */
    var decks by mutableStateOf<Decks?>(null)
    var active by mutableIntStateOf(0)

    /** Told about an old TrustR ranking already. */
    var trustrReminded = false

    /** Notes on their way out (signing, sending) after their composer closed. */
    var sending by mutableIntStateOf(0)

    /** Your account's preferences (reactions, proof of work…); null until loaded. */
    var prefs by mutableStateOf<Prefs?>(null)

    /** The notes you've bookmarked; null until first asked for. */
    var bookmarks by mutableStateOf<Set<String>?>(null)

    /** Link previews already asked for (null: that page had nothing to show). */
    val previews = HashMap<String, Preview?>()

    /** Outlives any one screen: a post still goes out if you leave it. */
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    val stack = mutableStateListOf<Entry>()

    init {
        scope.launch { prefs = runCatching { core.prefs() }.getOrNull() }
    }

    /** Change a preference: shown at once, saved, and put back if saving fails. */
    fun setPrefs(change: (Prefs) -> Prefs) {
        val before = prefs ?: return
        prefs = change(before)
        val wanted = prefs ?: return
        scope.launch { prefs = runCatching { core.setPrefs(wanted) }.getOrDefault(before) }
    }

    fun open(screen: Screen) {
        // Opening what's already on top (a double tap) does nothing.
        if (stack.lastOrNull()?.screen == screen) return
        stack.add(Entry(screen, core))
    }

    fun back() {
        stack.removeLastOrNull()?.open?.closeAll()
    }
}

val LocalSession = compositionLocalOf<Session> { error("not signed in") }
