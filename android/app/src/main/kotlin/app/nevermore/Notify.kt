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
import uniffi.nm_mobile.Notice
import java.util.concurrent.TimeUnit

/**
 * Checks for replies, mentions, likes, reposts and zaps about every 15
 * minutes while the app is closed, and only when there's a network. Each
 * check connects, asks the relays once for what's new since the last one,
 * and disconnects again: no connection is kept open in between, which is
 * what spares the battery.
 */
class NotifyWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val context = applicationContext
        val seen = context.getSharedPreferences("notify", Context.MODE_PRIVATE)
        return try {
            // On screen: the app shows what's new itself.
            if (Engine.onScreen) return Result.success()
            val core = Engine.core(context)
            // The signer only, not the account's lists and network again.
            if (core.account() == null && core.restoreSessionQuietly() == null) return Result.success()
            val now = System.currentTimeMillis() / 1000
            // The first check starts from now: no flood of old news.
            val since = seen.getLong("since", now)
            val notices = core.newNotifications(since.toULong(), 20u)
            seen.edit().putLong("since", notices.maxOfOrNull { it.at.toLong() } ?: since).apply()
            if (notices.isNotEmpty() && !Engine.onScreen) show(context, notices)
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

        fun line(n: Notice): String = when {
            n.action.isNotEmpty() && n.text.isNotEmpty() -> "${n.who} ${n.action}: ${n.text}"
            n.action.isNotEmpty() -> "${n.who} ${n.action}"
            else -> "${n.who}: ${n.text}"
        }

        /** The sorts of notification, each with its own switch here and its own channel in Android's settings. */
        val sorts = listOf(
            "mention" to "Mentions",
            "reply" to "Replies and comments",
            "reaction" to "Reactions",
            "repost" to "Reposts",
            "zap" to "Zaps",
        )

        /** Is this sort switched on (Settings › Notifications)? */
        fun wants(context: Context, sort: String): Boolean =
            context.getSharedPreferences("notify", Context.MODE_PRIVATE).getBoolean("sort:$sort", true)

        /** One notification as it's drawn: enough to draw it again after a reply from the shade. */
        data class Card(val id: String, val who: String, val said: String, val sort: String, val open: String, val at: Long) {
            /** Its number in the shade. */
            val number get() = id.hashCode()

            /** Replies and mentions can be answered; a like or a zap has nothing to answer. */
            val answerable get() = sort == "reply" || sort == "mention"

            fun data(): Data = workDataOf("id" to id, "who" to who, "said" to said, "sort" to sort, "open" to open, "at" to at)

            companion object {
                fun from(data: Data): Card? {
                    return Card(
                        data.getString("id") ?: return null, data.getString("who") ?: "", data.getString("said") ?: "",
                        data.getString("sort") ?: "mention", data.getString("open") ?: return null, data.getLong("at", 0),
                    )
                }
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
                    .setData(android.net.Uri.parse("nevermore://note/${card.open}"))
                    .putExtra(OPEN, card.open)
                    .putExtra("token", Engine.token(context))
                    .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val words = if (status == null) card.said else "${card.said}\n\n$status"
            val note = NotificationCompat.Builder(context, card.sort.takeIf { s -> sorts.any { it.first == s } } ?: "mention")
                .setSmallIcon(R.drawable.ic_notify)
                .setColor(0xFF9A5CFF.toInt())
                .setContentTitle(card.who)
                .setContentText(status ?: card.said)
                .setStyle(NotificationCompat.BigTextStyle().bigText(words))
                .setWhen(card.at * 1000)
                .setShowWhen(true)
                .setContentIntent(open)
                .setAutoCancel(true)
                .setOnlyAlertOnce(quiet)
                .setGroup(GROUP)
            if (leaveAfter > 0) note.setTimeoutAfter(leaveAfter)
            if (card.answerable && leaveAfter == 0L) {
                val box = RemoteInput.Builder(NotifyActions.TEXT).setLabel("Reply to ${card.who}").build()
                note.addAction(
                    NotificationCompat.Action.Builder(0, "Reply", NotifyActions.intent(context, NotifyActions.REPLY, card))
                        .addRemoteInput(box)
                        .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_REPLY)
                        .setShowsUserInterface(false)
                        // A reply is a public post in your name: a locked phone asks to be unlocked first.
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

        /** One notification for each thing that happened. */
        private fun show(context: Context, all: List<Notice>) {
            if (ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
            val notices = all.filter { wants(context, it.sort) }
            if (notices.isEmpty()) return
            val manager = context.getSystemService(NotificationManager::class.java)
            // The single channel of earlier versions.
            manager.deleteNotificationChannel(CHANNEL)
            for ((sort, name) in sorts) {
                manager.createNotificationChannel(NotificationChannel(sort, name, NotificationManager.IMPORTANCE_DEFAULT))
            }
            // Oldest first, so the newest ends up on top.
            for (n in notices.sortedBy { it.at }) {
                val said = line(n).removePrefix("${n.who}: ").removePrefix("${n.who} ")
                post(context, Card(n.id, n.who, said, n.sort, n.open, n.at.toLong()))
            }
            val shade = NotificationManagerCompat.from(context)
            // What Android folds them under when there are several.
            val app = PendingIntent.getActivity(
                context, 0,
                Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val newest = notices.maxBy { it.at }
            val summary = NotificationCompat.Builder(context, newest.sort.takeIf { s -> sorts.any { it.first == s } } ?: "mention")
                .setSmallIcon(R.drawable.ic_notify)
                .setColor(0xFF9A5CFF.toInt())
                .setContentTitle("Nevermore")
                .setContentText(line(newest))
                .setStyle(NotificationCompat.InboxStyle().also { style -> notices.take(6).forEach { style.addLine(line(it)) } })
                .setContentIntent(app)
                .setAutoCancel(true)
                .addAction(0, "Mark all as read", NotifyActions.intent(context, NotifyActions.READ_ALL, null))
                .setGroup(GROUP)
                .setGroupSummary(true)
                // The summary stays quiet: each one under it has already made its sound.
                .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
                .build()
            shade.notify(SUMMARY, summary)
        }

        /** Stop checking, keeping where it had got to (turned off in settings). */
        fun pause(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork("notify")
        }

        /** Keep checking in the background (call when signed in), unless it's turned off. */
        fun schedule(context: Context) {
            if (!context.getSharedPreferences("notify", Context.MODE_PRIVATE).getBoolean("on", true)) return
            val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
            val every = PeriodicWorkRequestBuilder<NotifyWorker>(15, TimeUnit.MINUTES).setConstraints(online).build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork("notify", ExistingPeriodicWorkPolicy.KEEP, every)
        }

        /** Stop checking (signed out). */
        fun cancel(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork("notify")
            // Where it had got to goes; which sorts you want stays.
            context.getSharedPreferences("notify", Context.MODE_PRIVATE).edit().remove("since").apply()
        }

        /** Debug: one check in a few seconds (time to leave the screen: on it, a check does nothing). */
        fun checkNow(context: Context) {
            WorkManager.getInstance(context).enqueue(OneTimeWorkRequestBuilder<NotifyWorker>().setInitialDelay(8, TimeUnit.SECONDS).build())
        }
    }
}
