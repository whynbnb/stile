package me.whynbnb.stile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import org.json.JSONObject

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
    private external fun nativeDrainLogs(): String

    private var running = false

    override fun onCreate() {
        super.onCreate()
        instance = this
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> stopTunnel()
            else -> {
                try {
                    startTunnel(intent)
                } catch (t: Throwable) {
                    // Always report startup failures so the Flutter side does
                    // not stay stuck waiting for a result.
                    deliver(errorJson(t.message ?: t.toString()))
                    stopTunnel()
                }
            }
        }
        return START_STICKY
    }

    private fun startTunnel(intent: Intent?) {
        val config = intent?.getStringExtra("config") ?: "{}"
        val mtu = intent?.getIntExtra("mtu", 1400) ?: 1400

        postForegroundNotification()

        val builder = Builder()
            .setSession("Stile")
            .setMtu(mtu)
            // The interface address must differ from the DNS server address,
            // otherwise queries to 10.0.0.1 are delivered locally by the kernel
            // and never reach the TUN device (classic tun2socks pitfall).
            .addAddress("10.0.0.2", 24)
            .addRoute("0.0.0.0", 0)
            .addDnsServer("10.0.0.1")
            .setBlocking(false)
        // Always claim IPv6 so traffic cannot leak over the physical network.
        // When IPv6 is disabled, the Rust engine drops these flows.
        builder.addAddress("fd00::2", 128)
        builder.addRoute("::", 0)
        builder.addDnsServer("fd00::1")
        // Belt and braces: make sure the app's own traffic never enters the
        // tunnel, even if VpnService.protect() were unavailable.
        try {
            builder.addDisallowedApplication(packageName)
        } catch (_: Throwable) {
            // Some OEM builds refuse self-exclusion; protect() still covers us.
        }

        val pfd: ParcelFileDescriptor = try {
            builder.establish()
        } catch (_: Throwable) {
            null
        } ?: run {
            deliver(errorJson("VpnService.establish() failed"))
            return
        }

        // Rust takes ownership of the descriptor and closes it on shutdown.
        val fd = pfd.detachFd()
        running = true

        // nativeStart() blocks until the engine is ready (or times out). Never
        // do that on the main thread: it would trip the ANR watchdog.
        Thread({
            val result = try {
                nativeStart(config, fd)
            } catch (t: Throwable) {
                errorJson(t.message ?: t.toString())
            }
            val ok = try {
                JSONObject(result).optBoolean("ok", false)
            } catch (_: Throwable) {
                false
            }
            deliver(result)
            if (!ok) {
                stopTunnel()
            }
        }, "stile-engine-start").start()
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

    private fun errorJson(message: String): String =
        JSONObject().put("ok", false).put("error", message).toString()

    private fun postForegroundNotification() {
        val manager = getSystemService(NotificationManager::class.java)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            manager.createNotificationChannel(
                NotificationChannel(
                    CHANNEL_ID,
                    getString(R.string.vpn_channel_name),
                    NotificationManager.IMPORTANCE_LOW
                )
            )
        }
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        val notification = builder
            .setContentTitle(getString(R.string.vpn_notification_title))
            .setContentText(getString(R.string.vpn_notification_active))
            .setSmallIcon(android.R.drawable.stat_sys_warning)
            .setOngoing(true)
            .build()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
            )
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    companion object {
        const val ACTION_START = "me.whynbnb.stile.action.START"
        const val ACTION_STOP = "me.whynbnb.stile.action.STOP"
        private const val CHANNEL_ID = "stile"
        private const val NOTIFICATION_ID = 0x5711

        @Volatile
        private var instance: StileVpnService? = null

        init {
            System.loadLibrary("stile")
        }

        fun status(): String = instance?.nativeStatus() ?: """{"running":false}"""

        fun logs(): String = instance?.nativeDrainLogs() ?: "[]"

        fun stop(context: Context) {
            try {
                context.startService(
                    Intent(context, StileVpnService::class.java).setAction(ACTION_STOP)
                )
            } catch (_: Throwable) {
                // Service may already be stopped or restricted by the OS.
            }
            // Also stop immediately in-process for a snappy UI.
            instance?.stopTunnel()
        }
    }
}
