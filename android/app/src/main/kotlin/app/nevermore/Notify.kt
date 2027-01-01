package app.nevermore

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.RemoteInput
import androidx.core.content.ContextCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.Data
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import uniffi.nm_mobile.Alert
import uniffi.nm_mobile.Wanted
import java.util.concurrent.TimeUnit

/**
 * Checks for messages, replies, mentions, likes, reposts and zaps about
 * every 15 minutes while the app is closed, and only when there's a
 * network. Each check connects, asks the relays once for what's new, and
 * disconnects again: no connection is kept open in between, which is what
 * spares the battery. With instant alerts on (AlertService) it stays as a
 * backup; what alerted once isn't said again.
 */
class NotifyWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val context = applicationContext
        val seen = context.getSharedPreferences("notify", Context.MODE_PRIVATE)
        // If Android stopped it, and lets it start from here.
        AlertService.startIfWanted(context)
        return try {
            // On screen: the app shows what's new itself.
            if (Engine.onScreen) return Result.success()
            val core = Engine.core(context)
            // The signer only, not the account's lists and network again.
            if (core.account() == null && core.restoreSessionQuietly() == null) return Result.success()
            val now = System.currentTimeMillis() / 1000
            // The first check starts from now: no flood of old news.
            val first = seen.getLong("first", seen.getLong("since", now))
            // A quarter of an hour more than needed: some relays are late.
            val since = maxOf(first, seen.getLong("since", now) - 900)
            val offset = java.util.TimeZone.getDefault().getOffset(now * 1000) / 1000L
            val found = core.checkAlerts(since.toULong(), 20u, offset, wanted(context))
            seen.edit().putLong("first", first).putLong("since", now).apply()
            if (!Engine.onScreen) show(context, found)
            // The check connected to ask; it disconnects again when done.
            Engine.restIfAway()
            Result.success()
        } catch (e: Exception) {
            // The signer or the network wasn't there: the next round tries again.
            Engine.restIfAway()
            Result.success()
        }
    }

    companion object {
        private const val CHANNEL = "activity"
        private const val GROUP = "app.nevermore.activity"

        /** The heading Android folds the others under. */
        private const val SUMMARY = 1

        /** The intent extra naming the note a notification opens. */
        const val OPEN = "open"

        /** The sorts of notification, each with its own switch here and its own channel in Android's settings. */
        val sorts = listOf(
            "message" to "Messages",
            "reply" to "Replies and comments",
            "mention" to "Mentions",
            "reaction" to "Reactions",
            "repost" to "Reposts",
            "zap" to "Zaps",
        )

        /** Is this sort switched on (Settings › Notifications)? */
        fun wants(context: Context, sort: String): Boolean =
            context.getSharedPreferences("notify", Context.MODE_PRIVATE).getBoolean("sort:$sort", true)

        /** Every sort's switch, as the core asks for them. */
        fun wanted(context: Context) = Wanted(
            messages = wants(context, "message"), replies = wants(context, "reply"), mentions = wants(context, "mention"),
            zaps = wants(context, "zap"), reactions = wants(context, "reaction"), reposts = wants(context, "repost"),
        )

        /** One notification as it's drawn: enough to draw it again after a reply from the shade. */
        data class Card(
            /** The same for the same note or conversation. */
            val key: String,
            val sort: String,
            val who: String,
            /** "replied to you" */
            val did: String,
            val text: String,
            /** The note or conversation it opens. */
            val open: String,
            /** What an answer goes to ("" when there's nothing to answer). */
            val answer: String,
            val at: Long,
        ) {
            /** Its number in the shade. */
            val number get() = key.hashCode()
            val message get() = sort == "message"

            fun data(): Data = workDataOf("key" to key, "sort" to sort, "who" to who, "did" to did, "text" to text, "open" to open, "answer" to answer, "at" to at)

            fun bundle() = android.os.Bundle().apply {
                putString("key", key); putString("sort", sort); putString("who", who); putString("did", did)
                putString("text", text); putString("open", open); putString("answer", answer); putLong("at", at)
            }

            companion object {
                fun of(a: Alert) = Card(a.key, a.sort, a.who, a.did, a.text, a.open, a.answer, a.at.toLong())

                private fun read(text: (String) -> String?, at: Long): Card? = Card(
                    text("key") ?: return null, text("sort") ?: "mention", text("who") ?: "", text("did") ?: "",
                    text("text") ?: "", text("open") ?: "", text("answer") ?: "", at,
                )

                fun from(data: Data): Card? = read(data::getString, data.getLong("at", 0))
                fun from(bundle: android.os.Bundle): Card? = read(bundle::getString, bundle.getLong("at"))
            }
        }

        /**
         * Put one notification in the shade (or redraw it). Tapping opens its
         * note; "Reply" answers it from the shade; "Mark as read" clears it.
         * `status`: a line about a reply from the shade ("Sending…", or why it
         * failed), shown under what was said. `quiet`: a redraw makes no sound.
         * `leaveAfter`: milliseconds until Android takes it away (0 = it stays).
         */
        fun post(context: Context, card: Card, status: String? = null, quiet: Boolean = false, leaveAfter: Long = 0) {
            if (ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
            val open = PendingIntent.getActivity(
                context, card.number,
                Intent(context, MainActivity::class.java)
                    .setAction(Intent.ACTION_VIEW)
                    // Each its own, or Android would hand every tap the same note.
                    .setData(android.net.Uri.parse("nevermore://note/${card.key}"))
                    .putExtra(OPEN, if (card.message) "dm:${card.open}" else card.open)
                    .putExtra("token", Engine.token(context))
                    .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val title = if (card.message) card.who else "${card.who} ${card.did}"
            val said = card.text.ifEmpty { card.did }
            val words = if (status == null) said else "$said\n\n$status"
            val channel = card.sort.takeIf { s -> sorts.any { it.first == s } } ?: "mention"
            // A locked screen says who, not what (unless Android is set to show everything).
            val locked = NotificationCompat.Builder(context, channel)
                .setSmallIcon(R.drawable.ic_notify)
                .setColor(0xFF9A5CFF.toInt())
                .setContentTitle(card.who)
                .setContentText(card.did)
                .setWhen(card.at * 1000)
                .build()
            val note = NotificationCompat.Builder(context, channel)
                .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
                .setPublicVersion(locked)
                .setSmallIcon(R.drawable.ic_notify)
                .setColor(0xFF9A5CFF.toInt())
                .setContentTitle(title)
                .setContentText(status ?: said)
                .setStyle(NotificationCompat.BigTextStyle().bigText(words))
                .setWhen(card.at * 1000)
                .setShowWhen(true)
                .setContentIntent(open)
                .setAutoCancel(true)
                // More likes on a note make no second sound; another message does.
                .setOnlyAlertOnce(quiet || !card.message)
                .setCategory(if (card.message) NotificationCompat.CATEGORY_MESSAGE else NotificationCompat.CATEGORY_SOCIAL)
                .setGroup(GROUP)
            if (leaveAfter > 0) note.setTimeoutAfter(leaveAfter)
            if (card.answer.isNotEmpty() && leaveAfter == 0L) {
                val box = RemoteInput.Builder(NotifyActions.TEXT).setLabel("Reply to ${card.who}").build()
                note.addAction(
                    NotificationCompat.Action.Builder(0, "Reply", NotifyActions.intent(context, NotifyActions.REPLY, card))
                        .addRemoteInput(box)
                        .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_REPLY)
                        .setShowsUserInterface(false)
                        // A reply goes out in your name: a locked phone asks to be unlocked first.
                        .setAuthenticationRequired(true)
                        .build(),
                )
            }
            note.addAction(
                NotificationCompat.Action.Builder(0, "Mark as read", NotifyActions.intent(context, NotifyActions.READ, card))
                    .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_MARK_AS_READ)
                    .setShowsUserInterface(false)
                    .build(),
            )
            NotificationManagerCompat.from(context).notify(card.number, note.build())
        }

        /** Take one notification out of the shade, and the heading over them once it's the last. */
        fun clear(context: Context, number: Int) {
            val manager = context.getSystemService(NotificationManager::class.java)
            manager.cancel(number)
            val left = manager.activeNotifications.count { it.id != number && it.id != SUMMARY && it.notification.group == GROUP }
            if (left == 0) manager.cancel(SUMMARY)
        }

        /** Take them all out. */
        fun clearAll(context: Context) {
            val manager = context.getSystemService(NotificationManager::class.java)
            manager.activeNotifications.filter { it.notification.group == GROUP }.forEach { manager.cancel(it.id) }
            manager.cancel(SUMMARY)
        }

        /** You've looked at your notifications in the app: theirs go, messages stay. */
        fun clearNews(context: Context) {
            val manager = context.getSystemService(NotificationManager::class.java)
            val ours = manager.activeNotifications.filter { it.notification.group == GROUP && it.id != SUMMARY }
            val (messages, news) = ours.partition { it.notification.channelId == "message" }
            news.forEach { manager.cancel(it.id) }
            if (messages.isEmpty()) manager.cancel(SUMMARY)
        }

        /** You've read a conversation in the app. */
        fun clearConversation(context: Context, id: String) {
            clear(context, "dm:$id".hashCode())
            clear(context, "dm:waiting".hashCode())
        }

        /** Show these, each in place of an earlier one about the same note or conversation. */
        fun show(context: Context, all: List<Alert>) {
            if (ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
            val cards = all.filter { wants(context, it.sort) }.map { Card.of(it) }
            if (cards.isEmpty()) return
            val manager = context.getSystemService(NotificationManager::class.java)
            // The single channel of earlier versions.
            manager.deleteNotificationChannel(CHANNEL)
            for ((sort, name) in sorts) {
                val weight = if (sort == "message") NotificationManager.IMPORTANCE_HIGH else NotificationManager.IMPORTANCE_DEFAULT
                manager.createNotificationChannel(NotificationChannel(sort, name, weight))
            }
            // Oldest first, so the newest ends up on top.
            for (card in cards.sortedBy { it.at }) post(context, card)
            // What Android folds them under when there are several.
            val app = PendingIntent.getActivity(
                context, 0,
                Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val newest = cards.maxBy { it.at }
            val summary = NotificationCompat.Builder(context, newest.sort.takeIf { s -> sorts.any { it.first == s } } ?: "mention")
                .setSmallIcon(R.drawable.ic_notify)
                .setColor(0xFF9A5CFF.toInt())
                .setContentTitle("Nevermore")
                .setContentText("${newest.who} ${newest.did}".trim())
                .setStyle(NotificationCompat.InboxStyle().also { style -> cards.takeLast(6).reversed().forEach { style.addLine("${it.who} ${it.did}".trim()) } })
                .setContentIntent(app)
                .setAutoCancel(true)
                .addAction(0, "Mark all as read", NotifyActions.intent(context, NotifyActions.READ_ALL, null))
                .setGroup(GROUP)
                .setGroupSummary(true)
                // The summary stays quiet: each one under it has already made its sound.
                .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
                .build()
            NotificationManagerCompat.from(context).notify(SUMMARY, summary)
        }

        /** Stop checking, keeping where it had got to (turned off in settings). */
        fun pause(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork("notify")
            AlertService.stop(context)
        }

        /** Keep checking in the background (call when signed in), unless it's turned off. */
        fun schedule(context: Context) {
            if (!context.getSharedPreferences("notify", Context.MODE_PRIVATE).getBoolean("on", true)) return
            AlertService.startIfWanted(context)
            val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
            val every = PeriodicWorkRequestBuilder<NotifyWorker>(15, TimeUnit.MINUTES).setConstraints(online).build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork("notify", ExistingPeriodicWorkPolicy.KEEP, every)
        }

        /** Stop checking (signed out). */
        fun cancel(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork("notify")
            AlertService.stop(context)
            clearAll(context)
            // Where it had got to goes; which sorts you want stays.
            context.getSharedPreferences("notify", Context.MODE_PRIVATE).edit().remove("since").remove("first").apply()
        }

        /** Debug: one check in a few seconds (time to leave the screen: on it, a check does nothing). */
        fun checkNow(context: Context) {
            WorkManager.getInstance(context).enqueue(OneTimeWorkRequestBuilder<NotifyWorker>().setInitialDelay(8, TimeUnit.SECONDS).build())
        }
    }
}
