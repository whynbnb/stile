package me.whynbnb.stile

/** Result sink shared between the Flutter activity and the VPN service. */
object VpnBridge {
    @Volatile
    var onResult: ((String) -> Unit)? = null
}
