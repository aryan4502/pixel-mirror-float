package com.aryantyagi.pixelmirror

import android.content.Context
import android.net.wifi.WifiManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.io.OutputStreamWriter
import java.net.Inet4Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.Socket
import java.nio.ByteBuffer
import java.nio.ByteOrder

object PairingClient {
    suspend fun sendHandshake(
        context: Context,
        pcIp: String,
        pcPort: Int,
        token: String,
        adbPort: Int,
        telemetry: JSONObject
    ): Result<Unit> = withContext(Dispatchers.IO) {
        try {
            val allIps = getAllDeviceIpv4s(context)
            val primaryIp = allIps.firstOrNull().orEmpty()
            val fallbackIps = JSONArray(allIps.drop(1))

            val payload = JSONObject().apply {
                put("token", token)
                put("device_ip", primaryIp)
                put("fallback_ips", fallbackIps)
                put("adb_port", adbPort)
                put("telemetry", telemetry)
            }

            Socket().use { socket ->
                socket.connect(InetSocketAddress(pcIp, pcPort), 5000)
                val writer = OutputStreamWriter(socket.getOutputStream())
                writer.write(payload.toString() + "\n")
                writer.flush()

                val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
                val responseLine = reader.readLine() ?: throw Exception("Empty response from PC")
                val respJson = JSONObject(responseLine)
                if (!respJson.optBoolean("ok", false)) {
                    throw Exception(respJson.optString("message", "Pairing rejected"))
                }
            }
            Result.success(Unit)
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    /**
     * Collects Wi-Fi/Hotspot IP plus any Tailscale/VPN (100.64.0.0/10) IPv4 addresses
     * so the PC can connect across different networks or offline hotspots.
     */
    @Suppress("DEPRECATION")
    private fun getAllDeviceIpv4s(context: Context): List<String> {
        val ips = linkedSetOf<String>()
        val wm = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        val ipInt = wm.connectionInfo.ipAddress
        if (ipInt != 0) {
            val bytes = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(ipInt).array()
            InetAddress.getByAddress(bytes).hostAddress?.let { ips.add(it) }
        }

        try {
            val interfaces = NetworkInterface.getNetworkInterfaces()
            while (interfaces.hasMoreElements()) {
                val iface = interfaces.nextElement()
                if (!iface.isUp || iface.isLoopback) continue
                val addrs = iface.inetAddresses
                while (addrs.hasMoreElements()) {
                    val addr = addrs.nextElement()
                    if (addr is Inet4Address && !addr.isLoopbackAddress) {
                        addr.hostAddress?.let { ips.add(it) }
                    }
                }
            }
        } catch (_: Exception) {
        }
        return ips.toList()
    }
}
