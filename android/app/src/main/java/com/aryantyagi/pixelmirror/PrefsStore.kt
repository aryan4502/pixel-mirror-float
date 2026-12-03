package com.aryantyagi.pixelmirror

import android.content.Context
import android.content.SharedPreferences

data class PairedPcConfig(
    val pcName: String,
    val pcIp: String,
    val pairingPort: Int,
    val adbPort: Int
)

class PrefsStore(context: Context) {
    private val prefs: SharedPreferences =
        context.getSharedPreferences("pixel_mirror_prefs", Context.MODE_PRIVATE)

    fun getPairedPc(): PairedPcConfig? {
        val ip = prefs.getString("pc_ip", null) ?: return null
        return PairedPcConfig(
            pcName = prefs.getString("pc_name", "Windows PC") ?: "Windows PC",
            pcIp = ip,
            pairingPort = prefs.getInt("pairing_port", 57420),
            adbPort = prefs.getInt("adb_port", 5555)
        )
    }

    fun savePairedPc(config: PairedPcConfig) {
        prefs.edit()
            .putString("pc_name", config.pcName)
            .putString("pc_ip", config.pcIp)
            .putInt("pairing_port", config.pairingPort)
            .putInt("adb_port", config.adbPort)
            .apply()
    }

    fun clearPairedPc() {
        prefs.edit()
            .remove("pc_name")
            .remove("pc_ip")
            .remove("pairing_port")
            .remove("adb_port")
            .apply()
    }

    fun isAutoConnectEnabled(): Boolean = prefs.getBoolean("auto_connect", true)

    fun setAutoConnectEnabled(enabled: Boolean) {
        prefs.edit().putBoolean("auto_connect", enabled).apply()
    }

    fun getGithubRepo(): String =
        prefs.getString("github_repo", "aryan4502/pixel-mirror-float")
            ?: "aryan4502/pixel-mirror-float"

    fun setGithubRepo(ownerRepo: String) {
        prefs.edit().putString("github_repo", ownerRepo.trim()).apply()
    }
}
