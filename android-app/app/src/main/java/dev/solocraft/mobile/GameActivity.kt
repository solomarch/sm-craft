package dev.solocraft.mobile

import android.os.Bundle
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import org.json.JSONObject
import java.io.File

class GameActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val raw = intent.getStringExtra("launch_spec") ?: "{}"
        val spec = runCatching { JSONObject(raw) }.getOrNull() ?: JSONObject()
        val instName = spec.optString("instanceName", "Minecraft")
        val mcVer = spec.optString("mcVersion", "")
        val loader = spec.optString("loader", "vanilla")
        val javaMajor = spec.optInt("javaMajor", 21)
        val mainClass = spec.optString("mainClass", "net.minecraft.client.main.Main")
        val cpCount = spec.optJSONArray("classpath")?.length() ?: 0

        val runtimeDir = filesDir.resolve("SoloCraft/android-runtime/jre$javaMajor")
        val javaBin = File(runtimeDir, "bin/java")
        val jliLib = File(runtimeDir, "lib/jli/libjli.so")
        val hasRuntime = javaBin.exists() || jliLib.exists()

        setContent {
            SmCraftTheme {
                GameSurfaceScreen(
                    instName = instName,
                    mcVer = mcVer,
                    loader = loader,
                    javaMajor = javaMajor,
                    mainClass = mainClass,
                    cpCount = cpCount,
                    hasRuntime = hasRuntime,
                    runtimePath = runtimeDir.absolutePath,
                    onExit = { finish() },
                )
            }
        }
    }
}

@Composable
fun GameSurfaceScreen(
    instName: String,
    mcVer: String,
    loader: String,
    javaMajor: Int,
    mainClass: String,
    cpCount: Int,
    hasRuntime: Boolean,
    runtimePath: String,
    onExit: () -> Unit,
) {
    var activeControl by remember { mutableStateOf("Ready") }

    Box(Modifier.fillMaxSize().background(Color.Black)) {
        AndroidView(
            factory = { ctx ->
                SurfaceView(ctx).apply {
                    holder.addCallback(object : SurfaceHolder.Callback {
                        override fun surfaceCreated(holder: SurfaceHolder) {}
                        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}
                        override fun surfaceDestroyed(holder: SurfaceHolder) {}
                    })
                }
            },
            modifier = Modifier.fillMaxSize(),
        )

        // Top HUD status bar
        Surface(
            color = Penumbra.Bg.copy(alpha = 0.82f),
            shape = RoundedCornerShape(10.dp),
            border = BorderStroke(1.dp, Penumbra.Border),
            modifier = Modifier.align(Alignment.TopCenter).padding(top = 10.dp),
        ) {
            Row(
                Modifier.padding(horizontal = 14.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text("$instName · $mcVer ($loader)", color = Penumbra.Text, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                Text("$cpCount jars · Java $javaMajor", color = Penumbra.Accent, fontSize = 11.sp)
                Text(activeControl, color = Penumbra.Ok, fontSize = 11.sp)
                TextButton(onClick = onExit, contentPadding = PaddingValues(horizontal = 8.dp, vertical = 0.dp)) {
                    Text("Exit", color = Penumbra.Danger, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                }
            }
        }

        // Native Android JVM/OpenJDK runtime execution is pending as a separate feature.
        // For now, GameActivity validates the launch spec and checks whether a runtime directory exists.
        if (!hasRuntime) {
            Surface(
                color = Penumbra.Panel.copy(alpha = 0.92f),
                shape = RoundedCornerShape(14.dp),
                border = BorderStroke(1.dp, Penumbra.Border),
                modifier = Modifier.align(Alignment.Center).padding(24.dp).widthIn(max = 480.dp),
            ) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("Game Files Ready · Runtime Integration Pending", color = Penumbra.Accent, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                    Text(
                        "Downloaded $cpCount libraries & assets for Minecraft $mcVer ($loader).\nMain class: $mainClass",
                        color = Penumbra.Text,
                        fontSize = 12.sp,
                    )
                    Text(
                        "Native Android OpenJDK $javaMajor + GL4ES runtime execution is not yet integrated in this build.\nExpected runtime directory:\n$runtimePath",
                        color = Penumbra.Muted,
                        fontSize = 11.sp,
                    )
                }
            }
        } else {
            Surface(
                color = Penumbra.Panel.copy(alpha = 0.92f),
                shape = RoundedCornerShape(14.dp),
                border = BorderStroke(1.dp, Penumbra.Border),
                modifier = Modifier.align(Alignment.Center).padding(24.dp).widthIn(max = 480.dp),
            ) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("Runtime Detected · Launch Integration Pending", color = Penumbra.Accent, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                    Text(
                        "Found Android Java $javaMajor files in:\n$runtimePath",
                        color = Penumbra.Text,
                        fontSize = 12.sp,
                    )
                    Text(
                        "In-process JVM/GL4ES bootstrap is pending and is not yet wired to this surface.",
                        color = Penumbra.Muted,
                        fontSize = 11.sp,
                    )
                }
            }
        }

        // Left virtual D-Pad
        Column(
            Modifier.align(Alignment.BottomStart).padding(20.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            TouchKey("W") { activeControl = "Forward (W)" }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                TouchKey("A") { activeControl = "Left (A)" }
                TouchKey("S") { activeControl = "Back (S)" }
                TouchKey("D") { activeControl = "Right (D)" }
            }
        }

        // Right action buttons
        Row(
            Modifier.align(Alignment.BottomEnd).padding(20.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.Bottom,
        ) {
            TouchKey("ATK") { activeControl = "Attack" }
            TouchKey("USE") { activeControl = "Use / Place" }
            TouchKey("SNEAK") { activeControl = "Sneak" }
            TouchKey("JUMP", accent = true) { activeControl = "Jump" }
        }
    }
}

@Composable
fun TouchKey(label: String, accent: Boolean = false, onTap: () -> Unit) {
    Surface(
        onClick = onTap,
        color = if (accent) Penumbra.Accent.copy(alpha = 0.25f) else Penumbra.Panel.copy(alpha = 0.72f),
        shape = if (label.length <= 2) RoundedCornerShape(10.dp) else CircleShape,
        border = BorderStroke(1.dp, if (accent) Penumbra.Accent else Penumbra.Border),
        modifier = Modifier.size(width = if (label.length > 2) 60.dp else 46.dp, height = 46.dp),
    ) {
        Box(contentAlignment = Alignment.Center) {
            Text(label, color = Penumbra.Text, fontSize = 11.sp, fontWeight = FontWeight.Bold)
        }
    }
}
