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
import androidx.core.content.ContextCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import uniffi.nm_mobile.Notice
import java.util.concurrent.TimeUnit

/**
 * Checks for replies, mentions, likes, reposts and zaps about every 15
 * minutes while the app is closed, and only when there's a network. No
 * connection is kept open in between, which is what spares the battery.
 */
class NotifyWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val context = applicationContext
        val seen = context.getSharedPreferences("notify", Context.MODE_PRIVATE)
        return try {
            val core = Engine.core(context)
            if (core.account() == null && core.restoreSession() == null) return Result.success()
            val now = System.currentTimeMillis() / 1000
            // The first check starts from now: no flood of old news.
            val since = seen.getLong("since", now)
            val notices = core.newNotifications(since.toULong(), 20u)
            seen.edit().putLong("since", notices.maxOfOrNull { it.at.toLong() } ?: since).apply()
            if (notices.isNotEmpty() && !Engine.onScreen) show(context, notices)
            Result.success()
        } catch (e: Exception) {
            // The signer or the network wasn't there: the next round tries again.
            Result.success()
        }
    }

    companion object {
        private const val CHANNEL = "activity"
        private const val GROUP = "app.nevermore.activity"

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

        /** One notification for each thing that happened; tapping it opens that note. */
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
            val shade = NotificationManagerCompat.from(context)
            // Oldest first, so the newest ends up on top.
            for (n in notices.sortedBy { it.at }) {
                val open = PendingIntent.getActivity(
                    context, n.id.hashCode(),
                    Intent(context, MainActivity::class.java)
                        .setAction(Intent.ACTION_VIEW)
                        // Each its own, or Android would hand every tap the same note.
                        .setData(android.net.Uri.parse("nevermore://note/${n.open}"))
                        .putExtra(OPEN, n.open)
                        .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP),
                    PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                )
                val said = line(n).removePrefix("${n.who}: ").removePrefix("${n.who} ")
                val note = NotificationCompat.Builder(context, n.sort.takeIf { s -> sorts.any { it.first == s } } ?: "mention")
                    .setSmallIcon(R.drawable.ic_notify)
                    .setColor(0xFF9A5CFF.toInt())
                    .setContentTitle(n.who)
                    .setContentText(said)
                    .setStyle(NotificationCompat.BigTextStyle().bigText(said))
                    .setWhen(n.at.toLong() * 1000)
                    .setShowWhen(true)
                    .setContentIntent(open)
                    .setAutoCancel(true)
                    .setGroup(GROUP)
                    .build()
                shade.notify(n.id.hashCode(), note)
            }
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
                .setGroup(GROUP)
                .setGroupSummary(true)
                // The summary stays quiet: each one under it has already made its sound.
                .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
                .build()
            shade.notify(1, summary)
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

        /** Debug: one check right now. */
        fun checkNow(context: Context) {
            WorkManager.getInstance(context).enqueue(OneTimeWorkRequestBuilder<NotifyWorker>().build())
        }
    }
}
