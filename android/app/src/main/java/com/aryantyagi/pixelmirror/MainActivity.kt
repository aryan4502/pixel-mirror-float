package com.aryantyagi.pixelmirror

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.launch
import org.json.JSONObject

private val Alabaster = Color(0xFFF4F2ED)
private val Charcoal = Color(0xFF1A1B1E)
private val SignalOrange = Color(0xFFFF4D00)
private val SubtleBorder = Color(0x221A1B1E)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val prefs = PrefsStore(this)

        setContent {
            MaterialTheme(
                colorScheme = lightColorScheme(
                    background = Alabaster,
                    surface = Color.White,
                    primary = SignalOrange,
                    onBackground = Charcoal,
                    onSurface = Charcoal
                )
            ) {
                CompanionApp(activity = this, prefs = prefs)
            }
        }
    }
}

@Composable
fun CompanionApp(activity: ComponentActivity, prefs: PrefsStore) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    var pairedPc by remember { mutableStateOf(prefs.getPairedPc()) }
    var autoConnect by remember { mutableStateOf(prefs.isAutoConnectEnabled()) }
    var showSettings by remember { mutableStateOf(false) }
    var statusMessage by remember { mutableStateOf<String?>(null) }
    var scanningLocked by remember { mutableStateOf(false) }

    var hasCameraPerm by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
                PackageManager.PERMISSION_GRANTED
        )
    }
    val permLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted -> hasCameraPerm = granted }

    LaunchedEffect(pairedPc, autoConnect) {
        try {
            val svcIntent = Intent(context, AutoConnectService::class.java)
            if (pairedPc != null && autoConnect) {
                ContextCompat.startForegroundService(context, svcIntent)
            } else {
                context.stopService(svcIntent)
            }
        } catch (_: Exception) {
        }
    }

    Surface(modifier = Modifier.fillMaxSize(), color = Alabaster) {
        if (showSettings) {
            SettingsScreen(
                prefs = prefs,
                pairedPc = pairedPc,
                onUpdatePcIp = { newIp ->
                    pairedPc?.let {
                        val updated = it.copy(pcIp = newIp)
                        prefs.savePairedPc(updated)
                        pairedPc = updated
                    }
                },
                onBack = { showSettings = false }
            )
            return@Surface
        }

        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(24.dp),
            verticalArrangement = Arrangement.SpaceBetween
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column {
                    Text(
                        "PIXEL MIRROR",
                        fontWeight = FontWeight.Bold,
                        fontSize = 18.sp,
                        color = Charcoal
                    )
                    Text(
                        "WIRELESS COMPANION",
                        fontFamily = FontFamily.Monospace,
                        fontSize = 11.sp,
                        color = Color(0xFF6B6E76)
                    )
                }
                IconButton(onClick = { showSettings = true }) {
                    Icon(Icons.Default.Settings, contentDescription = "Settings", tint = Charcoal)
                }
            }

            if (pairedPc == null) {
                // STATE 1: UNPAIRED (QR Code Scanner)
                Column(
                    modifier = Modifier.weight(1f).padding(vertical = 20.dp),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    if (!hasCameraPerm) {
                        Button(
                            onClick = { permLauncher.launch(Manifest.permission.CAMERA) },
                            colors = ButtonDefaults.buttonColors(containerColor = SignalOrange)
                        ) {
                            Text("Enable Camera for QR Pairing")
                        }
                    } else {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .aspectRatio(0.85f)
                                .border(1.dp, SubtleBorder, RoundedCornerShape(18.dp))
                        ) {
                            QrScannerView(
                                modifier = Modifier.fillMaxSize(),
                                onQrScanned = { rawJson ->
                                    if (scanningLocked) return@QrScannerView
                                    scanningLocked = true
                                    scope.launch {
                                        try {
                                            val qr = JSONObject(rawJson)
                                            val ip = qr.getString("ip")
                                            val port = qr.getInt("port")
                                            val adbPort = qr.optInt("adb_port", 5555)
                                            val token = qr.getString("token")
                                            val pcName = qr.optString("pc_name", "Windows PC")
                                            statusMessage = "Connecting to $ip:$port…"
                                            val telemetry = DeviceTelemetry.extract(activity)

                                            val res = PairingClient.sendHandshake(
                                                context, ip, port, token, adbPort, telemetry
                                            )
                                            if (res.isSuccess) {
                                                val cfg = PairedPcConfig(pcName, ip, port, adbPort)
                                                prefs.savePairedPc(cfg)
                                                pairedPc = cfg
                                                statusMessage = null
                                            } else {
                                                statusMessage = res.exceptionOrNull()?.message
                                                scanningLocked = false
                                            }
                                        } catch (e: Exception) {
                                            statusMessage = "Invalid QR: ${e.message}"
                                            scanningLocked = false
                                        }
                                    }
                                }
                            )
                        }
                        Spacer(Modifier.height(14.dp))
                        Text(
                            statusMessage ?: "Point camera at the QR code on your Windows desktop.",
                            fontSize = 13.sp,
                            color = Color(0xFF5B5E66)
                        )
                    }
                }
            } else {
                // STATE 2: PAIRED
                val pc = pairedPc!!
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(Color.White, RoundedCornerShape(18.dp))
                        .border(1.dp, SubtleBorder, RoundedCornerShape(18.dp))
                        .padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(14.dp)
                ) {
                    Text(
                        "CONNECTED",
                        fontFamily = FontFamily.Monospace,
                        fontSize = 11.sp,
                        color = SignalOrange,
                        fontWeight = FontWeight.Bold
                    )
                    Text(
                        "Connected to ${pc.pcName}",
                        fontSize = 20.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = Charcoal
                    )
                    Text(
                        "${pc.pcIp}:${pc.adbPort}",
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        color = Color(0xFF6B6E76)
                    )

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text("Background Auto-Connect", fontSize = 14.sp, color = Charcoal)
                        Switch(
                            checked = autoConnect,
                            onCheckedChange = {
                                autoConnect = it
                                prefs.setAutoConnectEnabled(it)
                            }
                        )
                    }

                    OutlinedButton(
                        onClick = {
                            prefs.clearPairedPc()
                            pairedPc = null
                            scanningLocked = false
                        },
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("Re-pair / Unpair", color = Charcoal)
                    }
                }
            }

            Text(
                "v${BuildConfig.VERSION_NAME}",
                fontFamily = FontFamily.Monospace,
                fontSize = 11.sp,
                color = Color(0xFF6B6E76)
            )
        }
    }
}

@Composable
fun SettingsScreen(
    prefs: PrefsStore,
    pairedPc: PairedPcConfig?,
    onUpdatePcIp: (String) -> Unit,
    onBack: () -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    var repo by remember { mutableStateOf(prefs.getGithubRepo()) }
    var pcIp by remember { mutableStateOf(pairedPc?.pcIp ?: "") }
    var updateStatus by remember { mutableStateOf("Current APK: v${BuildConfig.VERSION_NAME}") }
    var downloadUrl by remember { mutableStateOf<String?>(null) }
    var progress by remember { mutableFloatStateOf(0f) }
    var downloading by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack) {
                Icon(Icons.Default.ArrowBack, contentDescription = "Back", tint = Charcoal)
            }
            Text("Settings", fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Charcoal)
        }

        OutlinedTextField(
            value = repo,
            onValueChange = {
                repo = it
                prefs.setGithubRepo(it)
            },
            label = { Text("GitHub Repository (owner/repo)") },
            modifier = Modifier.fillMaxWidth()
        )

        if (pairedPc != null) {
            OutlinedTextField(
                value = pcIp,
                onValueChange = { pcIp = it },
                label = { Text("Paired PC IP Address") },
                modifier = Modifier.fillMaxWidth()
            )
            Button(
                onClick = { onUpdatePcIp(pcIp) },
                colors = ButtonDefaults.buttonColors(containerColor = Charcoal)
            ) {
                Text("Update PC IP")
            }
        }

        HorizontalDivider()

        Text(updateStatus, fontFamily = FontFamily.Monospace, fontSize = 12.sp, color = Charcoal)

        if (downloading) {
            LinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth())
        }

        Button(
            onClick = {
                scope.launch {
                    updateStatus = "Checking GitHub Releases…"
                    val res = OtaUpdater.checkLatestRelease(repo, BuildConfig.VERSION_NAME)
                    res.onSuccess { info ->
                        if (info.updateAvailable && info.apkDownloadUrl != null) {
                            updateStatus = "Update v${info.latestVersion} ready!"
                            downloadUrl = info.apkDownloadUrl
                        } else {
                            updateStatus = "Up to date (v${info.latestVersion})"
                        }
                    }.onFailure { err ->
                        updateStatus = "Check failed: ${err.message}"
                    }
                }
            },
            colors = ButtonDefaults.buttonColors(containerColor = SignalOrange),
            modifier = Modifier.fillMaxWidth()
        ) {
            Text("Check for Updates")
        }

        downloadUrl?.let { url ->
            Button(
                onClick = {
                    downloading = true
                    scope.launch {
                        OtaUpdater.downloadAndInstallApk(context, url) { p ->
                            progress = p
                        }.onFailure { err ->
                            updateStatus = "Install failed: ${err.message}"
                            downloading = false
                        }
                    }
                },
                colors = ButtonDefaults.buttonColors(containerColor = Charcoal),
                modifier = Modifier.fillMaxWidth()
            ) {
                Text("Download & Install APK")
            }
        }
    }
}
