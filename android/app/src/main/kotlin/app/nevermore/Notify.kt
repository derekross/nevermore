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

        fun line(n: Notice): String = when {
            n.action.isNotEmpty() && n.text.isNotEmpty() -> "${n.who} ${n.action}: ${n.text}"
            n.action.isNotEmpty() -> "${n.who} ${n.action}"
            else -> "${n.who}: ${n.text}"
        }

        private fun show(context: Context, notices: List<Notice>) {
            if (ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
            val manager = context.getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL, "Replies, mentions and reactions", NotificationManager.IMPORTANCE_DEFAULT),
            )
            val open = PendingIntent.getActivity(
                context, 0,
                Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val first = notices.first()
            val title = if (notices.size == 1) first.who else "${notices.size} new on Nevermore"
            val style = NotificationCompat.InboxStyle()
            notices.take(6).forEach { style.addLine(line(it)) }
            val note = NotificationCompat.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_notify)
                .setColor(0xFF9A5CFF.toInt())
                .setContentTitle(title)
                .setContentText(if (notices.size == 1) line(first).removePrefix("${first.who}: ").removePrefix("${first.who} ") else line(first))
                .setStyle(if (notices.size > 1) style else NotificationCompat.BigTextStyle().bigText(line(first)))
                .setContentIntent(open)
                .setAutoCancel(true)
                .build()
            NotificationManagerCompat.from(context).notify(1, note)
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
            context.getSharedPreferences("notify", Context.MODE_PRIVATE).edit().clear().apply()
        }

        /** Debug: one check right now. */
        fun checkNow(context: Context) {
            WorkManager.getInstance(context).enqueue(OneTimeWorkRequestBuilder<NotifyWorker>().build())
        }
    }
}
