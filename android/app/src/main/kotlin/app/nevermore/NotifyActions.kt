package app.nevermore

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.core.app.RemoteInput
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import kotlinx.coroutines.delay
import uniffi.nm_mobile.Extras

/**
 * The buttons on a notification: "Reply" (typed in the shade, or spoken to
 * a watch) and "Mark as read". Neither opens the app.
 */
class NotifyActions : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val card = intent.getBundleExtra(CARD)?.let { NotifyWorker.Companion.Card.from(it) }
        when (intent.action) {
            READ_ALL -> NotifyWorker.clearAll(context)
            READ -> card?.let { NotifyWorker.clear(context, it.number) }
            REPLY -> {
                card ?: return
                val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(TEXT)?.toString()?.trim().orEmpty()
                if (text.isEmpty()) {
                    // Nothing typed: put it back as it was (this also stops Android's spinner).
                    NotifyWorker.post(context, card, quiet = true)
                    return
                }
                // Redrawing it is what tells Android the reply was taken.
                NotifyWorker.post(context, card, "Sending your reply…", quiet = true)
                val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
                val work = OneTimeWorkRequestBuilder<ReplyWorker>()
                    .setConstraints(online)
                    .setInputData(androidx.work.Data.Builder().putAll(card.data()).putString(TEXT, text).build())
                    .build()
                WorkManager.getInstance(context).enqueue(work)
            }
        }
    }

    companion object {
        const val READ = "app.nevermore.notify.READ"
        const val READ_ALL = "app.nevermore.notify.READ_ALL"
        const val REPLY = "app.nevermore.notify.REPLY"
        const val TEXT = "text"
        private const val CARD = "card"

        /** What a button sends. `card`: the notification it's on (none for "Mark all as read"). */
        fun intent(context: Context, action: String, card: NotifyWorker.Companion.Card?): PendingIntent {
            val intent = Intent(context, NotifyActions::class.java).setAction(action)
            if (card != null) {
                // Each its own, or Android would hand every button the same notification.
                intent.setData(Uri.parse("nevermore://notice/${card.key}"))
                intent.putExtra(CARD, card.bundle())
            }
            // Android writes what was typed into the reply's intent, so that one
            // must be changeable: said outright from Android 12, and simply not
            // marked unchangeable before it (marking it so lost the reply there).
            val open = when {
                action != REPLY -> PendingIntent.FLAG_IMMUTABLE
                Build.VERSION.SDK_INT >= 31 -> PendingIntent.FLAG_MUTABLE
                else -> 0
            }
            return PendingIntent.getBroadcast(context, card?.number ?: 0, intent, open or PendingIntent.FLAG_UPDATE_CURRENT)
        }
    }
}

/**
 * Sends a reply typed in the shade. It signs and publishes like any other
 * reply (your usual proof of work included), so it can take a moment; the
 * notification says so, and goes once the reply is out.
 */
class ReplyWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val context = applicationContext
        val card = NotifyWorker.Companion.Card.from(inputData) ?: return Result.success()
        val text = inputData.getString(NotifyActions.TEXT) ?: return Result.success()
        try {
            val core = Engine.core(context)
            if (core.account() == null && core.restoreSessionQuietly() == null) throw IllegalStateException("signed out")
            // The relays and the signer, whose connections died while the app was away.
            runCatching { core.wakeForWork() }
            if (card.message) {
                core.sendMessage(card.answer, text)
                replied(context, card, text)
                return Result.success()
            }
            val sent = core.reply(card.answer, text, emptyList(), Extras(null, emptyList(), -1))
            // Signed and saved by now. No relay took it: the app has been in the
            // background and its connections may be dead without knowing it.
            // Connect afresh and send it again, a few times.
            var out = sent.acceptedBy > 0u
            var tries = 0
            while (!out && tries++ < 4) {
                runCatching { core.wake() }
                delay(4_000)
                // "2 of 3 relays took it"
                out = runCatching { core.broadcast(sent.id) }.getOrNull()?.substringBefore(' ')?.toIntOrNull()?.let { it > 0 } == true
            }
            if (out) {
                replied(context, card, text)
                return Result.success()
            } else {
                NotifyWorker.post(
                    context, card,
                    "Your reply is written but hasn't reached a relay: “$text”. It's on your profile in Nevermore; “Broadcast to my relays” in its menu sends it.",
                    quiet = true,
                )
            }
        } catch (e: Exception) {
            if (BuildConfig.DEBUG) android.util.Log.w("nevermore", "reply from the shade: $e")
            // Your words aren't lost: they're shown, and Reply is still there.
            NotifyWorker.post(context, card, "Your reply wasn't sent: “$text”. Tap to open Nevermore and send it there.", quiet = true)
        }
        // It connected to send; off screen, it disconnects again.
        Engine.restIfAway()
        return Result.success()
    }

    /**
     * Not taken away by us: Android keeps a notification you've just
     * answered on show if the app removes it. It says what you sent, then
     * goes by itself; the heading over it goes too if it was the last.
     */
    private suspend fun replied(context: Context, card: NotifyWorker.Companion.Card, text: String) {
        NotifyWorker.post(context, card, "You replied: $text", quiet = true, leaveAfter = 6_000)
        Engine.restIfAway()
        delay(7_000)
        NotifyWorker.clear(context, card.number)
    }
}
