package app.nevermore

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.os.Build
import android.os.IBinder
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Alert
import uniffi.nm_mobile.AlertListener
import uniffi.nm_mobile.Listening
import uniffi.nm_mobile.Wanted

/**
 * Instant alerts (Settings › Notifications, off by default): stays connected
 * to your inbox and message relays, and only those, while the rest of the
 * app rests. Android shows a permanent notice while it runs.
 */
class AlertService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private var started = false

    @Volatile
    private var listening: Listening? = null
    private var watching: ConnectivityManager.NetworkCallback? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // First, whatever follows: Android closes an app that promised this and didn't.
        val shown = runCatching {
            if (Build.VERSION.SDK_INT >= 34) startForeground(ID, notice(), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            else startForeground(ID, notice())
        }.isSuccess
        if (!shown || !wanted(this)) {
            stopSelf()
            return START_NOT_STICKY
        }
        if (!started) {
            started = true
            watchNetwork()
            scope.launch { listen() }
        }
        return START_STICKY
    }

    private suspend fun listen() {
        val context = applicationContext
        while (true) {
            try {
                val core = Engine.core(context)
                if (core.account() == null && core.restoreSessionQuietly() == null) {
                    // Signed out.
                    stopSelf()
                    return
                }
                val offset = java.util.TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000L
                val made = core.listen(offset, object : AlertListener {
                    // On screen: the app shows what's new itself.
                    override fun wanted(): Wanted? = if (Engine.onScreen) null else NotifyWorker.wanted(context)
                    override fun alerts(alerts: List<Alert>) {
                        if (!Engine.onScreen) NotifyWorker.show(context, alerts)
                    }
                })
                listening = made
                // Stopped while it was starting.
                if (!started) made.stop()
                return
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                // The signer or the network isn't there yet.
                delay(30_000)
            }
        }
    }

    /** Wi-Fi to mobile data and back: the old connections are dead. */
    private fun watchNetwork() {
        val manager = getSystemService(ConnectivityManager::class.java) ?: return
        val callback = object : ConnectivityManager.NetworkCallback() {
            private var last: Network? = null
            private var lost = false
            override fun onAvailable(network: Network) {
                if (lost || (last != null && last != network)) listening?.again()
                last = network
                lost = false
            }

            override fun onLost(network: Network) {
                if (network == last) lost = true
            }
        }
        if (runCatching { manager.registerDefaultNetworkCallback(callback) }.isSuccess) watching = callback
    }

    override fun onDestroy() {
        started = false
        watching?.let { runCatching { getSystemService(ConnectivityManager::class.java)?.unregisterNetworkCallback(it) } }
        scope.cancel()
        listening?.stop()
        listening = null
        super.onDestroy()
    }

    private fun notice(): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(NotificationChannel("instant", "Staying connected", NotificationManager.IMPORTANCE_MIN))
        val open = PendingIntent.getActivity(this, 3, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, "instant")
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle("Instant alerts are on")
            .setContentIntent(open)
            .setOngoing(true)
            .build()
    }

    companion object {
        private const val ID = 8

        private fun wanted(context: Context): Boolean {
            val kept = context.getSharedPreferences("notify", Context.MODE_PRIVATE)
            return kept.getBoolean("on", true) && kept.getBoolean("instant", false)
        }

        fun startIfWanted(context: Context) {
            if (!wanted(context)) return
            // Android doesn't always allow it from the background: the regular check carries on.
            runCatching { context.startForegroundService(Intent(context, AlertService::class.java)) }
        }

        fun stop(context: Context) {
            context.stopService(Intent(context, AlertService::class.java))
        }
    }
}

/** The phone restarted, or Nevermore was updated. */
class AlertStart : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_BOOT_COMPLETED || intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) AlertService.startIfWanted(context)
    }
}
