package dev.solocraft.mobile

import android.net.Uri
import android.os.Bundle
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.util.zip.ZipInputStream
import kotlin.math.roundToInt

data class TouchButtonCfg(
    val id: String,
    val label: String,
    val keyCode: Int,
    val kind: Int, // 0 = key, 1 = mouse button
    val xDp: Float,
    val yDp: Float,
    val sizeDp: Float = 54f,
)

private val PRESET_BINDS = listOf(
    Triple("Jump", 32, 0),
    Triple("Sneak", 340, 0),
    Triple("Sprint", 341, 0),
    Triple("Attack", 0, 1),
    Triple("Use", 1, 1),
    Triple("Inv", 69, 0),
    Triple("Drop", 81, 0),
    Triple("Swap", 70, 0),
    Triple("Esc", 256, 0),
    Triple("Slot 1", 49, 0),
    Triple("Slot 2", 50, 0),
    Triple("Slot 3", 51, 0),
)

private fun defaultTouchButtons(): List<TouchButtonCfg> = listOf(
    TouchButtonCfg("w", "W", 87, 0, 92f, 430f, 52f),
    TouchButtonCfg("a", "A", 65, 0, 32f, 490f, 52f),
    TouchButtonCfg("s", "S", 83, 0, 92f, 550f, 52f),
    TouchButtonCfg("d", "D", 68, 0, 152f, 490f, 52f),
    TouchButtonCfg("atk", "ATK", 0, 1, 760f, 420f, 58f),
    TouchButtonCfg("use", "USE", 1, 1, 840f, 420f, 58f),
    TouchButtonCfg("jump", "JMP", 32, 0, 800f, 500f, 62f),
    TouchButtonCfg("sneak", "SNK", 340, 0, 720f, 510f, 52f),
    TouchButtonCfg("inv", "INV", 69, 0, 420f, 560f, 48f),
)

private fun loadTouchLayout(file: File): List<TouchButtonCfg> {
    if (!file.isFile) return defaultTouchButtons()
    return runCatching {
        val arr = JSONArray(file.readText())
        List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            TouchButtonCfg(
                id = o.optString("id", "btn_$i"),
                label = o.optString("label", "BTN"),
                keyCode = o.optInt("keyCode", 32),
                kind = o.optInt("kind", 0),
                xDp = o.optDouble("xDp", 120.0).toFloat(),
                yDp = o.optDouble("yDp", 300.0).toFloat(),
                sizeDp = o.optDouble("sizeDp", 54.0).toFloat().coerceIn(36f, 96f),
            )
        }.ifEmpty { defaultTouchButtons() }
    }.getOrElse { defaultTouchButtons() }
}

private fun saveTouchLayout(file: File, items: List<TouchButtonCfg>) {
    runCatching {
        file.parentFile?.mkdirs()
        val arr = JSONArray()
        for (b in items) {
            arr.put(
                JSONObject()
                    .put("id", b.id)
                    .put("label", b.label)
                    .put("keyCode", b.keyCode)
                    .put("kind", b.kind)
                    .put("xDp", b.xDp.toDouble())
                    .put("yDp", b.yDp.toDouble())
                    .put("sizeDp", b.sizeDp.toDouble()),
            )
        }
        file.writeText(arr.toString(2))
    }
}

private fun detectRuntime(runtimeDir: File): Boolean {
    return File(runtimeDir, "lib/jli/libjli.so").isFile ||
        File(runtimeDir, "lib/aarch64/jli/libjli.so").isFile ||
        File(runtimeDir, "lib/amd64/jli/libjli.so").isFile ||
        File(runtimeDir, "bin/java").isFile
}

private fun extractRuntimeZip(ctx: android.content.Context, uri: Uri, destDir: File): Int {
    destDir.mkdirs()
    val canonicalDest = destDir.canonicalPath + File.separator
    var count = 0
    ctx.contentResolver.openInputStream(uri)?.use { raw ->
        ZipInputStream(raw.buffered()).use { zis ->
            var entry = zis.nextEntry
            while (entry != null) {
                val out = File(destDir, entry.name)
                if (!out.canonicalPath.startsWith(canonicalDest)) {
                    throw SecurityException("Unsafe zip path: ${entry.name}")
                }
                if (entry.isDirectory) {
                    out.mkdirs()
                } else {
                    out.parentFile?.mkdirs()
                    FileOutputStream(out).use { zis.copyTo(it) }
                    if (out.name == "java" || out.name.endsWith(".so")) {
                        out.setExecutable(true, false)
                    }
                    count++
                }
                zis.closeEntry()
                entry = zis.nextEntry
            }
        }
    } ?: error("Could not open selected archive")
    return count
}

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
        val layoutFile = filesDir.resolve("SoloCraft/touch-layout.json")

        setContent {
            SmCraftTheme {
                GameSurfaceScreen(
                    instName = instName,
                    mcVer = mcVer,
                    loader = loader,
                    javaMajor = javaMajor,
                    mainClass = mainClass,
                    cpCount = cpCount,
                    rawSpec = raw,
                    runtimeDir = runtimeDir,
                    layoutFile = layoutFile,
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
    rawSpec: String,
    runtimeDir: File,
    layoutFile: File,
    onExit: () -> Unit,
) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current

    var hasRuntime by remember { mutableStateOf(detectRuntime(runtimeDir)) }
    var launchState by remember { mutableStateOf("Ready") }
    var launchError by remember { mutableStateOf<String?>(null) }
    var jvmStarted by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        if (!hasRuntime) {
            launchState = "Downloading JRE..."
            launchError = null
            val abi = android.os.Build.SUPPORTED_ABIS.firstOrNull() ?: "arm64-v8a"
            val res = withContext(Dispatchers.IO) {
                runCatching { NativeBridge.ensureOk(NativeBridge.nativeDownloadRuntime(abi, runtimeDir.absolutePath)) }
            }
            res.onSuccess {
                hasRuntime = detectRuntime(runtimeDir)
                if (hasRuntime) {
                    launchState = "Starting JVM..."
                    val jres = withContext(Dispatchers.IO) {
                        runCatching { NativeBridge.ensureOk(NativeBridge.nativeLaunchJvm(runtimeDir.absolutePath, rawSpec)) }
                    }
                    jres.onSuccess {
                        jvmStarted = true
                        launchState = "Running"
                    }.onFailure { e ->
                        launchError = e.message ?: "JVM launch failed"
                        launchState = "Launch failed"
                    }
                } else {
                    launchState = "Runtime downloaded (libjli missing)"
                }
            }.onFailure { e ->
                launchError = e.message ?: "Auto runtime download failed"
                launchState = "Download failed"
            }
        }
    }

    var editMode by remember { mutableStateOf(false) }
    var buttons by remember { mutableStateOf(loadTouchLayout(layoutFile)) }
    var selectedId by remember { mutableStateOf<String?>(null) }
    var showAddDialog by remember { mutableStateOf(false) }

    val importLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            scope.launch {
                launchState = "Extracting runtime..."
                launchError = null
                val res = withContext(Dispatchers.IO) {
                    runCatching { extractRuntimeZip(ctx, uri, runtimeDir) }
                }
                res.onSuccess { n ->
                    hasRuntime = detectRuntime(runtimeDir)
                    launchState = if (hasRuntime) "Runtime ready ($n files)" else "Extracted $n files (libjli.so missing)"
                }.onFailure { e ->
                    launchError = e.message ?: "Runtime extraction failed"
                    launchState = "Import failed"
                }
            }
        }
    }

    Box(
        Modifier
            .fillMaxSize()
            .background(Color.Black)
            .pointerInput(editMode) {
                if (!editMode) {
                    detectDragGestures { change, dragAmount ->
                        change.consume()
                        NativeBridge.nativeSendInput(2, 0, dragAmount.x, dragAmount.y, true)
                    }
                }
            },
    ) {
        AndroidView(
            factory = { c ->
                SurfaceView(c).apply {
                    holder.addCallback(object : SurfaceHolder.Callback {
                        override fun surfaceCreated(holder: SurfaceHolder) {
                            runCatching { NativeBridge.nativeSetSurface(holder.surface, width, height) }
                        }

                        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
                            runCatching { NativeBridge.nativeSetSurface(holder.surface, width, height) }
                        }

                        override fun surfaceDestroyed(holder: SurfaceHolder) {
                            runCatching { NativeBridge.nativeSetSurface(null, 0, 0) }
                        }
                    })
                }
            },
            modifier = Modifier.fillMaxSize(),
        )

        // Top HUD status + Touch Editor bar
        Surface(
            color = Penumbra.Bg.copy(alpha = 0.88f),
            shape = RoundedCornerShape(12.dp),
            border = BorderStroke(1.dp, Penumbra.Border),
            modifier = Modifier.align(Alignment.TopCenter).padding(top = 10.dp),
        ) {
            Row(
                Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text("$instName · $mcVer ($loader)", color = Penumbra.Text, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                Text("$cpCount jars · JRE $javaMajor", color = Penumbra.Accent, fontSize = 11.sp)
                Text(launchState, color = Penumbra.Ok, fontSize = 11.sp)
                TextButton(
                    onClick = {
                        if (editMode) {
                            saveTouchLayout(layoutFile, buttons)
                            selectedId = null
                        }
                        editMode = !editMode
                    },
                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 0.dp),
                ) {
                    Text(if (editMode) "Save Layout" else "Edit Buttons", color = Penumbra.Accent, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                }
                if (editMode) {
                    TextButton(
                        onClick = { showAddDialog = true },
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 0.dp),
                    ) {
                        Text("+ Add", color = Penumbra.Ok, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                    }
                }
                TextButton(onClick = onExit, contentPadding = PaddingValues(horizontal = 8.dp, vertical = 0.dp)) {
                    Text("Exit", color = Penumbra.Danger, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                }
            }
        }

        // Center runtime / launch panel (auto-hides once JVM starts)
        if (!jvmStarted) {
            Surface(
                color = Penumbra.Panel.copy(alpha = 0.94f),
                shape = RoundedCornerShape(14.dp),
                border = BorderStroke(1.dp, Penumbra.Border),
                modifier = Modifier.align(Alignment.Center).padding(24.dp).widthIn(max = 500.dp),
            ) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        if (hasRuntime) "Android JRE $javaMajor Ready" else "Import Android JRE $javaMajor + GL4ES (.zip)",
                        color = Penumbra.Accent,
                        fontWeight = FontWeight.Bold,
                        fontSize = 15.sp,
                    )
                    Text(
                        "Instance prepared: $cpCount jars · Main: $mainClass\nRuntime dir: ${runtimeDir.absolutePath}",
                        color = Penumbra.Text,
                        fontSize = 12.sp,
                    )
                    if (launchError != null) {
                        Text(launchError!!, color = Penumbra.Danger, fontSize = 11.sp)
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        OutlinedButton(onClick = { importLauncher.launch(arrayOf("application/zip", "application/octet-stream", "*/*")) }) {
                            Text("Import Runtime .zip", color = Penumbra.Text, fontSize = 12.sp)
                        }
                        if (hasRuntime) {
                            Button(
                                onClick = {
                                    scope.launch {
                                        launchState = "Starting JVM..."
                                        launchError = null
                                        val res = withContext(Dispatchers.IO) {
                                            runCatching { NativeBridge.ensureOk(NativeBridge.nativeLaunchJvm(runtimeDir.absolutePath, rawSpec)) }
                                        }
                                        res.onSuccess {
                                            jvmStarted = true
                                            launchState = "Running"
                                        }.onFailure { e ->
                                            launchError = e.message ?: "JVM launch failed"
                                            launchState = "Launch failed"
                                        }
                                    }
                                },
                                colors = ButtonDefaults.buttonColors(containerColor = Penumbra.Accent),
                            ) {
                                Text("Launch Minecraft", color = Color.Black, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                            }
                        }
                    }
                }
            }
        }

        // Customizable Touch Buttons
        buttons.forEach { btn ->
            val selected = editMode && selectedId == btn.id
            val pxX = with(density) { btn.xDp.dp.toPx() }
            val pxY = with(density) { btn.yDp.dp.toPx() }
            Surface(
                color = if (selected) Penumbra.Accent.copy(alpha = 0.35f) else Penumbra.Panel.copy(alpha = 0.65f),
                shape = CircleShape,
                border = BorderStroke(1.5.dp, if (selected) Penumbra.Accent else Penumbra.Border),
                modifier = Modifier
                    .offset { IntOffset(pxX.roundToInt(), pxY.roundToInt()) }
                    .size(btn.sizeDp.dp)
                    .pointerInput(btn.id, editMode) {
                        if (editMode) {
                            detectDragGestures { change, drag ->
                                change.consume()
                                val dxDp = with(density) { drag.x.toDp().value }
                                val dyDp = with(density) { drag.y.toDp().value }
                                buttons = buttons.map {
                                    if (it.id == btn.id) it.copy(xDp = (it.xDp + dxDp).coerceAtLeast(0f), yDp = (it.yDp + dyDp).coerceAtLeast(48f))
                                    else it
                                }
                            }
                        } else {
                            detectTapGestures(
                                onPress = {
                                    launchState = btn.label
                                    NativeBridge.nativeSendInput(btn.kind, btn.keyCode, 0f, 0f, true)
                                    tryAwaitRelease()
                                    NativeBridge.nativeSendInput(btn.kind, btn.keyCode, 0f, 0f, false)
                                },
                            )
                        }
                    }
                    .pointerInput(btn.id, editMode) {
                        if (editMode) {
                            detectTapGestures { selectedId = btn.id }
                        }
                    },
            ) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text(btn.label, color = Penumbra.Text, fontWeight = FontWeight.Bold, fontSize = 11.sp)
                }
            }
        }

        // Selected button inspector in Edit Mode
        val sel = buttons.find { it.id == selectedId }
        if (editMode && sel != null) {
            Surface(
                color = Penumbra.Bg.copy(alpha = 0.92f),
                shape = RoundedCornerShape(10.dp),
                border = BorderStroke(1.dp, Penumbra.Accent),
                modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 12.dp),
            ) {
                Row(
                    Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("${sel.label} (${sel.sizeDp.toInt()}dp)", color = Penumbra.Text, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                    TextButton(onClick = {
                        buttons = buttons.map { if (it.id == sel.id) it.copy(sizeDp = (it.sizeDp - 6f).coerceAtLeast(36f)) else it }
                    }) { Text("-", color = Penumbra.Text) }
                    TextButton(onClick = {
                        buttons = buttons.map { if (it.id == sel.id) it.copy(sizeDp = (it.sizeDp + 6f).coerceAtMost(96f)) else it }
                    }) { Text("+", color = Penumbra.Text) }
                    TextButton(onClick = {
                        buttons = buttons.filterNot { it.id == sel.id }
                        selectedId = null
                    }) { Text("Delete", color = Penumbra.Danger, fontSize = 11.sp) }
                }
            }
        }

        if (showAddDialog) {
            AlertDialog(
                onDismissRequest = { showAddDialog = false },
                containerColor = Penumbra.Panel,
                title = { Text("Add Touch Button", color = Penumbra.Text, fontSize = 15.sp, fontWeight = FontWeight.Bold) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        PRESET_BINDS.chunked(3).forEach { rowItems ->
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                rowItems.forEach { (lbl, code, kind) ->
                                    OutlinedButton(onClick = {
                                        val nid = "btn_${System.currentTimeMillis()}"
                                        buttons = buttons + TouchButtonCfg(nid, lbl.take(4).uppercase(), code, kind, 360f, 300f, 54f)
                                        selectedId = nid
                                        showAddDialog = false
                                    }) {
                                        Text(lbl, color = Penumbra.Text, fontSize = 11.sp)
                                    }
                                }
                            }
                        }
                    }
                },
                confirmButton = {
                    TextButton(onClick = { showAddDialog = false }) {
                        Text("Close", color = Penumbra.Muted)
                    }
                },
            )
        }
    }
}
