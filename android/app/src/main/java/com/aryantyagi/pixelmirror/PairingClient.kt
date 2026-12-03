package com.aryantyagi.pixelmirror

import android.content.Context
import android.net.wifi.WifiManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.io.OutputStreamWriter
import java.net.InetAddress
import java.net.InetSocketAddress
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
            val localIp = getLocalWifiIp(context)
            val payload = JSONObject().apply {
                put("token", token)
                put("device_ip", localIp)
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

    @Suppress("DEPRECATION")
    private fun getLocalWifiIp(context: Context): String {
        val wm = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        val ipInt = wm.connectionInfo.ipAddress
        if (ipInt == 0) return ""
        val bytes = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(ipInt).array()
        return InetAddress.getByAddress(bytes).hostAddress ?: ""
    }
}
