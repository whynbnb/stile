package me.whynbnb.stile

import android.app.Activity
import android.content.Intent
import android.net.VpnService
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

/**
 * Hosts the Flutter UI. All VPN work happens in [StileVpnService]; this class
 * only mediates the `stile/vpn` method channel and the system VPN permission
 * dialog.
 */
class MainActivity : FlutterActivity() {
    private var pendingResult: MethodChannel.Result? = null
    private var pendingConfig: String? = null
    private var pendingIpv6 = false
    private var pendingMtu = 1400

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, CHANNEL).setMethodCallHandler { call, result ->
            when (call.method) {
                "start" -> {
                    val config = call.argument<String>("config") ?: "{}"
                    val ipv6 = call.argument<Boolean>("ipv6") ?: false
                    val mtu = call.argument<Int>("mtu") ?: 1400
                    requestStart(result, config, ipv6, mtu)
                }
                "stop" -> {
                    Thread({
                        StileVpnService.stop(this)
                        runOnUiThread { result.success(null) }
                    }, "stile-engine-stop").start()
                }
                "status" -> result.success(StileVpnService.status())
                "logs" -> result.success(StileVpnService.logs())
                else -> result.notImplemented()
            }
        }
    }

    private fun requestStart(result: MethodChannel.Result, config: String, ipv6: Boolean, mtu: Int) {
        val consent = VpnService.prepare(this)
        if (consent != null) {
            pendingResult = result
            pendingConfig = config
            pendingIpv6 = ipv6
            pendingMtu = mtu
            startActivityForResult(consent, REQUEST_VPN)
        } else {
            launchService(result, config, ipv6, mtu)
        }
    }

    private fun launchService(result: MethodChannel.Result, config: String, ipv6: Boolean, mtu: Int) {
        VpnBridge.onResult = { json -> runOnUiThread { result.success(json) } }
        val intent = Intent(this, StileVpnService::class.java).apply {
            action = StileVpnService.ACTION_START
            putExtra("config", config)
            putExtra("ipv6", ipv6)
            putExtra("mtu", mtu)
        }
        startForegroundService(intent)
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != REQUEST_VPN) return
        val result = pendingResult ?: return
        val config = pendingConfig
        val ipv6 = pendingIpv6
        val mtu = pendingMtu
        pendingResult = null
        pendingConfig = null
        if (resultCode == Activity.RESULT_OK && config != null) {
            launchService(result, config, ipv6, mtu)
        } else {
            result.success("""{"ok":false,"error":"VPN permission denied"}""")
        }
    }

    companion object {
        private const val CHANNEL = "stile/vpn"
        private const val REQUEST_VPN = 0x5711
    }
}
