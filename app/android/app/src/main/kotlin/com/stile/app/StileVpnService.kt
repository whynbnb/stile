package com.stile.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor

/**
 * Android VPN service.
 *
 * Establishes a TUN interface through [VpnService], hands the file descriptor
 * to the Rust engine (which owns it from then on) and forwards commands to the
 * JNI entry points implemented in `stile-ffi`.
 *
 * Routes are owned by Android here, so the Rust engine must run with
 * `route.manage = false`.
 */
class StileVpnService : VpnService() {
    private external fun nativeStart(config: String, tunFd: Int): String
    private external fun nativeStop()
    private external fun nativeStatus(): String

    private var running = false

    override fun onCreate() {
        super.onCreate()
        instance = this
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> stopTunnel()
            else -> startTunnel(intent)
        }
        return START_STICKY
    }

    private fun startTunnel(intent: Intent?) {
        val config = intent?.getStringExtra("config") ?: "{}"
        val ipv6 = intent?.getBooleanExtra("ipv6", false) ?: false
        val mtu = intent?.getIntExtra("mtu", 1400) ?: 1400

        postForegroundNotification()

        val builder = Builder()
            .setSession("Stile")
            .setMtu(mtu)
            .addAddress("10.0.0.1", 24)
            .addRoute("0.0.0.0", 0)
            .addDnsServer("10.0.0.1")
            .setBlocking(false)
        if (ipv6) {
            builder.addAddress("fd00::1", 128)
            builder.addRoute("::", 0)
            builder.addDnsServer("fd00::1")
        }

        val pfd: ParcelFileDescriptor = try {
            builder.establish()
        } catch (t: Throwable) {
            null
        } ?: run {
            deliver("""{"ok":false,"error":"VpnService.establish() failed"}""")
            return
        }

        // Rust takes ownership of the descriptor and closes it on shutdown.
        val fd = pfd.detachFd()
        running = true
        val result = nativeStart(config, fd)
        deliver(result)
    }

    private fun stopTunnel() {
        if (running) {
            running = false
            try {
                nativeStop()
            } catch (_: Throwable) {
            }
        }
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onRevoke() {
        stopTunnel()
        super.onRevoke()
    }

    override fun onDestroy() {
        stopTunnel()
        instance = null
        super.onDestroy()
    }

    private fun deliver(json: String) {
        VpnBridge.onResult?.invoke(json)
        VpnBridge.onResult = null
    }

    private fun postForegroundNotification() {
        val manager = getSystemService(NotificationManager::class.java)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL_ID, "Stile", NotificationManager.IMPORTANCE_LOW)
            )
        }
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        val notification = builder
            .setContentTitle("Stile")
            .setContentText("Tunnel is active")
            .setSmallIcon(android.R.drawable.stat_sys_warning)
            .setOngoing(true)
            .build()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    companion object {
        const val ACTION_START = "com.stile.app.action.START"
        const val ACTION_STOP = "com.stile.app.action.STOP"
        private const val CHANNEL_ID = "stile"
        private const val NOTIFICATION_ID = 0x5711

        @Volatile
        private var instance: StileVpnService? = null

        init {
            System.loadLibrary("stile")
        }

        fun status(): String =
            instance?.nativeStatus() ?: """{"running":false}"""

        fun stop(context: Context) {
            context.startService(
                Intent(context, StileVpnService::class.java).setAction(ACTION_STOP)
            )
            // Also stop immediately in-process for a snappy UI.
            instance?.stopTunnel()
        }
    }
}
