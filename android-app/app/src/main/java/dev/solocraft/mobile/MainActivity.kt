package dev.solocraft.mobile

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

enum class MobileTab(val label: String) {
    Play("Play"),
    Instances("Instances"),
    Mods("Mods"),
    Settings("Settings"),
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val dataDir = filesDir.resolve("SoloCraft").absolutePath
        setContent {
            SmCraftTheme {
                SmCraftMobileApp(dataDir = dataDir)
            }
        }
    }
}

fun fmtBytes(b: Long): String {
    if (b >= 1_073_741_824) return String.format("%.1f GB", b / 1_073_741_824.0)
    if (b >= 1_048_576) return String.format("%.1f MB", b / 1_048_576.0)
    return "${(b / 1024).coerceAtLeast(1)} KB"
}

fun normModKey(s: String): String = s.lowercase().replace(Regex("[^a-z0-9]"), "")

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SmCraftMobileApp(dataDir: String) {
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }
    val context = LocalContext.current
    var launching by remember { mutableStateOf(false) }

    var ready by remember { mutableStateOf(false) }
    var initError by remember { mutableStateOf<String?>(null) }
    var tab by remember { mutableStateOf(MobileTab.Play) }

    var instances by remember { mutableStateOf<List<InstanceItem>>(emptyList()) }
    var selectedId by remember { mutableStateOf<String?>(null) }
    var versions by remember { mutableStateOf<List<String>>(emptyList()) }
    var accounts by remember { mutableStateOf(AccountsState(emptyList(), null)) }
    var usage by remember { mutableStateOf<List<UsageItem>>(emptyList()) }

    var showCreate by remember { mutableStateOf(false) }
    var showVersionSwitch by remember { mutableStateOf<InstanceItem?>(null) }

    fun toast(msg: String) {
        scope.launch { snackbar.showSnackbar(msg) }
    }

    fun refreshCore() {
        scope.launch {
            try {
                val (instList, accState, usageList) = withContext(Dispatchers.IO) {
                    val i = NativeBridge.parseInstances(NativeBridge.listInstances())
                    val a = NativeBridge.parseAccounts(NativeBridge.listAccounts())
                    val u = NativeBridge.parseUsage(NativeBridge.storageUsage())
                    Triple(i, a, u)
                }
                instances = instList
                if (selectedId == null || instList.none { it.id == selectedId }) {
                    selectedId = instList.firstOrNull()?.id
                }
                accounts = accState
                usage = usageList
            } catch (e: Exception) {
                toast(e.message ?: "Failed to refresh")
            }
        }
    }

    LaunchedEffect(Unit) {
        try {
            withContext(Dispatchers.IO) {
                NativeBridge.ensureOk(NativeBridge.init(dataDir))
            }
            ready = true
            refreshCore()
            launch(Dispatchers.IO) {
                try {
                    val v = NativeBridge.parseVersions(NativeBridge.listVersions())
                    withContext(Dispatchers.Main) { versions = v }
                } catch (_: Exception) {
                }
            }
        } catch (e: Exception) {
            initError = e.message ?: "Initialization failed"
        }
    }

    val selected = instances.find { it.id == selectedId }

    Scaffold(
        containerColor = Penumbra.Bg,
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
            TopAppBar(
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = Penumbra.Panel,
                    titleContentColor = Penumbra.Text,
                ),
                title = {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("SM CRAFT", fontWeight = FontWeight.ExtraBold, fontSize = 16.sp, letterSpacing = 0.8.sp)
                        Surface(
                            color = Penumbra.Accent.copy(alpha = 0.14f),
                            shape = RoundedCornerShape(6.dp),
                            border = BorderStroke(1.dp, Penumbra.Accent.copy(alpha = 0.45f)),
                        ) {
                            Text(
                                "MOBILE 1.7.8",
                                color = Penumbra.Accent,
                                fontSize = 10.sp,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp),
                            )
                        }
                    }
                },
                actions = {
                    IconButton(onClick = { showCreate = true }) {
                        Icon(Icons.Rounded.Add, contentDescription = "New instance", tint = Penumbra.Accent)
                    }
                },
            )
        },
        bottomBar = {
            NavigationBar(containerColor = Penumbra.Panel, contentColor = Penumbra.Text) {
                MobileTab.entries.forEach { t ->
                    val icon = when (t) {
                        MobileTab.Play -> Icons.Rounded.PlayArrow
                        MobileTab.Instances -> Icons.Rounded.GridView
                        MobileTab.Mods -> Icons.Rounded.Extension
                        MobileTab.Settings -> Icons.Rounded.Settings
                    }
                    NavigationBarItem(
                        selected = tab == t,
                        onClick = { tab = t },
                        icon = { Icon(icon, contentDescription = t.label) },
                        label = { Text(t.label, fontSize = 11.sp) },
                        colors = NavigationBarItemDefaults.colors(
                            selectedIconColor = Penumbra.Accent,
                            selectedTextColor = Penumbra.Accent,
                            indicatorColor = Penumbra.Accent.copy(alpha = 0.16f),
                            unselectedIconColor = Penumbra.Muted,
                            unselectedTextColor = Penumbra.Muted,
                        ),
                    )
                }
            }
        },
    ) { pad ->
        Box(modifier = Modifier.fillMaxSize().padding(pad)) {
            when {
                initError != null -> {
                    Column(
                        Modifier.fillMaxSize().padding(24.dp),
                        verticalArrangement = Arrangement.Center,
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Text("Engine Error", color = Penumbra.Danger, fontWeight = FontWeight.Bold, fontSize = 18.sp)
                        Spacer(Modifier.height(8.dp))
                        Text(initError ?: "", color = Penumbra.Muted)
                    }
                }
                !ready -> {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = Penumbra.Accent)
                    }
                }
                tab == MobileTab.Play -> {
                    PlayScreen(
                        selected = selected,
                        accounts = accounts,
                        totalInstances = instances.size,
                        onCreate = { showCreate = true },
                        onOpenInstances = { tab = MobileTab.Instances },
                        onOpenMods = { tab = MobileTab.Mods },
                        onSwitchVersion = { selected?.let { showVersionSwitch = it } },
                        onLaunchNote = {
                            val inst = selected ?: return@PlayScreen
                            if (launching) return@PlayScreen
                            scope.launch {
                                launching = true
                                toast("Preparing ${inst.name} (${inst.mcVersion})...")
                                try {
                                    val spec = withContext(Dispatchers.IO) {
                                        NativeBridge.parseLaunchSpec(NativeBridge.prepareLaunch(inst.id))
                                    }
                                    val intent = Intent(context, GameActivity::class.java).apply {
                                        putExtra("launch_spec", spec.rawJson)
                                    }
                                    context.startActivity(intent)
                                } catch (e: Exception) {
                                    toast(e.message ?: "Launch failed")
                                } finally {
                                    launching = false
                                }
                            }
                        },
                    )
                }
                tab == MobileTab.Instances -> {
                    InstancesScreen(
                        instances = instances,
                        selectedId = selectedId,
                        onSelect = { selectedId = it },
                        onOpenMods = {
                            selectedId = it
                            tab = MobileTab.Mods
                        },
                        onSwitchVersion = { showVersionSwitch = it },
                        onDelete = { inst ->
                            scope.launch {
                                try {
                                    withContext(Dispatchers.IO) {
                                        NativeBridge.ensureOk(NativeBridge.deleteInstance(inst.id))
                                    }
                                    toast("Deleted ${inst.name}")
                                    refreshCore()
                                } catch (e: Exception) {
                                    toast(e.message ?: "Delete failed")
                                }
                            }
                        },
                        onCreate = { showCreate = true },
                    )
                }
                tab == MobileTab.Mods -> {
                    ModsScreen(
                        inst = selected,
                        onGoInstances = { tab = MobileTab.Instances },
                        onToast = ::toast,
                    )
                }
                tab == MobileTab.Settings -> {
                    SettingsScreen(
                        accounts = accounts,
                        usage = usage,
                        onAddAccount = { user ->
                            scope.launch {
                                try {
                                    withContext(Dispatchers.IO) {
                                        NativeBridge.ensureOk(NativeBridge.addOfflineAccount(user))
                                    }
                                    refreshCore()
                                    toast("Added $user")
                                } catch (e: Exception) {
                                    toast(e.message ?: "Could not add account")
                                }
                            }
                        },
                        onSetActive = { id ->
                            scope.launch {
                                try {
                                    withContext(Dispatchers.IO) {
                                        NativeBridge.ensureOk(NativeBridge.setActiveAccount(id))
                                    }
                                    refreshCore()
                                } catch (e: Exception) {
                                    toast(e.message ?: "Error")
                                }
                            }
                        },
                    )
                }
            }
        }
    }

    if (showCreate) {
        CreateInstanceDialog(
            versions = versions.ifEmpty { listOf("1.21.4", "1.21.1", "1.20.4", "1.20.1") },
            onDismiss = { showCreate = false },
            onCreate = { name, mc, loader, group ->
                scope.launch {
                    try {
                        val created = withContext(Dispatchers.IO) {
                            NativeBridge.parseInstance(NativeBridge.createInstance(name, mc, group, loader, ""))
                        }
                        selectedId = created.id
                        showCreate = false
                        refreshCore()
                        toast("Created ${created.name}")
                    } catch (e: Exception) {
                        toast(e.message ?: "Failed to create instance")
                    }
                }
            },
        )
    }

    showVersionSwitch?.let { inst ->
        VersionSwitchDialog(
            inst = inst,
            versions = versions.ifEmpty { listOf("1.21.4", "1.21.1", "1.20.4", "1.20.1") },
            onDismiss = { showVersionSwitch = null },
            onApplied = { msg ->
                showVersionSwitch = null
                refreshCore()
                toast(msg)
            },
            onError = ::toast,
        )
    }
}

@Composable
fun PlayScreen(
    selected: InstanceItem?,
    accounts: AccountsState,
    totalInstances: Int,
    onCreate: () -> Unit,
    onOpenInstances: () -> Unit,
    onOpenMods: () -> Unit,
    onSwitchVersion: () -> Unit,
    onLaunchNote: () -> Unit,
) {
    val activeAcc = accounts.accounts.find { it.id == accounts.active } ?: accounts.accounts.firstOrNull()
    LazyColumn(
        modifier = Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Surface(
                color = Penumbra.Panel,
                shape = RoundedCornerShape(16.dp),
                border = BorderStroke(1.dp, Penumbra.Border),
            ) {
                Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("ACTIVE INSTANCE", color = Penumbra.Accent, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                    if (selected == null) {
                        Text("No instances yet", fontSize = 20.sp, fontWeight = FontWeight.Bold)
                        Text("Create a Minecraft instance to manage mods, versions, and launch profiles.", color = Penumbra.Muted, fontSize = 13.sp)
                        Button(
                            onClick = onCreate,
                            colors = ButtonDefaults.buttonColors(containerColor = Penumbra.Accent, contentColor = Penumbra.AccentInk),
                            modifier = Modifier.fillMaxWidth().height(48.dp),
                        ) {
                            Icon(Icons.Rounded.Add, null)
                            Spacer(Modifier.width(6.dp))
                            Text("Create First Instance", fontWeight = FontWeight.Bold)
                        }
                    } else {
                        Text(selected.name, fontSize = 22.sp, fontWeight = FontWeight.ExtraBold)
                        Text(
                            "Minecraft ${selected.mcVersion} · ${selected.loader.replaceFirstChar { it.uppercase() }} · ${selected.maxRamMb / 1024} GB",
                            color = Penumbra.Muted,
                            fontSize = 13.sp,
                        )
                        Button(
                            onClick = onLaunchNote,
                            colors = ButtonDefaults.buttonColors(containerColor = Penumbra.Accent, contentColor = Penumbra.AccentInk),
                            modifier = Modifier.fillMaxWidth().height(48.dp),
                        ) {
                            Icon(Icons.Rounded.PlayArrow, null)
                            Spacer(Modifier.width(6.dp))
                            Text("Launch Game", fontWeight = FontWeight.Bold)
                        }
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedButton(
                                onClick = onOpenMods,
                                modifier = Modifier.weight(1f),
                                border = BorderStroke(1.dp, Penumbra.Border),
                            ) {
                                Text("Mods", color = Penumbra.Text)
                            }
                            OutlinedButton(
                                onClick = onSwitchVersion,
                                modifier = Modifier.weight(1f),
                                border = BorderStroke(1.dp, Penumbra.Border),
                            ) {
                                Text("Switch Ver", color = Penumbra.Text)
                            }
                        }
                    }
                }
            }
        }
        item {
            Surface(
                color = Penumbra.Panel,
                shape = RoundedCornerShape(14.dp),
                border = BorderStroke(1.dp, Penumbra.Border),
            ) {
                Row(
                    Modifier.fillMaxWidth().padding(14.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column {
                        Text("PLAYER ACCOUNT", color = Penumbra.Muted, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                        Text(activeAcc?.username ?: "No account (add in Settings)", fontWeight = FontWeight.Bold, fontSize = 15.sp)
                    }
                    TextButton(onClick = onOpenInstances) {
                        Text("$totalInstances instances", color = Penumbra.Accent)
                    }
                }
            }
        }
    }

    pendingDelete?.let { inst ->
        AlertDialog(
            onDismissRequest = { pendingDelete = null },
            containerColor = Penumbra.Panel,
            title = { Text("Delete Instance?", fontWeight = FontWeight.Bold) },
            text = {
                Text(
                    "Remove \"${inst.name}\" (${inst.mcVersion}) and all of its files? This cannot be undone.",
                    color = Penumbra.Muted,
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        pendingDelete = null
                        onDelete(inst)
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = Penumbra.Danger, contentColor = Color.White),
                ) {
                    Text("Delete")
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingDelete = null }) { Text("Cancel") }
            },
        )
    }
}

@Composable
fun InstancesScreen(
    instances: List<InstanceItem>,
    selectedId: String?,
    onSelect: (String) -> Unit,
    onOpenMods: (String) -> Unit,
    onSwitchVersion: (InstanceItem) -> Unit,
    onDelete: (InstanceItem) -> Unit,
    onCreate: () -> Unit,
) {
    var query by remember { mutableStateOf("") }
    var pendingDelete by remember { mutableStateOf<InstanceItem?>(null) }
    val filtered = remember(instances, query) {
        val q = query.trim().lowercase()
        if (q.isEmpty()) instances
        else instances.filter {
            it.name.lowercase().contains(q) || it.mcVersion.lowercase().contains(q) || it.loader.lowercase().contains(q)
        }
    }
    Column(Modifier.fillMaxSize().padding(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                placeholder = { Text("Search instances...", color = Penumbra.Muted) },
                leadingIcon = { Icon(Icons.Rounded.Search, null, tint = Penumbra.Muted) },
                singleLine = true,
                modifier = Modifier.weight(1f),
            )
            FilledIconButton(
                onClick = onCreate,
                colors = IconButtonDefaults.filledIconButtonColors(containerColor = Penumbra.Accent, contentColor = Penumbra.AccentInk),
            ) {
                Icon(Icons.Rounded.Add, contentDescription = "New")
            }
        }
        Spacer(Modifier.height(10.dp))
        if (filtered.isEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text("No instances found", color = Penumbra.Muted)
            }
        } else {
            LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                items(filtered, key = { it.id }) { inst ->
                    val sel = inst.id == selectedId
                    Surface(
                        color = Penumbra.Panel,
                        shape = RoundedCornerShape(14.dp),
                        border = BorderStroke(1.dp, if (sel) Penumbra.Accent else Penumbra.Border),
                        modifier = Modifier.fillMaxWidth().clickable { onSelect(inst.id) },
                    ) {
                        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                Box(
                                    Modifier.size(38.dp).clip(RoundedCornerShape(10.dp)).background(Penumbra.Panel2),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(inst.name.take(2).uppercase(), fontWeight = FontWeight.ExtraBold, color = Penumbra.Accent)
                                }
                                Column(Modifier.weight(1f)) {
                                    Text(inst.name, fontWeight = FontWeight.Bold, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    Text("${inst.mcVersion} · ${inst.loader} · ${inst.maxRamMb / 1024} GB", color = Penumbra.Muted, fontSize = 12.sp)
                                }
                            }
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                OutlinedButton(onClick = { onOpenMods(inst.id) }, modifier = Modifier.weight(1f)) {
                                    Text("Mods", fontSize = 12.sp, color = Penumbra.Text)
                                }
                                OutlinedButton(onClick = { onSwitchVersion(inst) }, modifier = Modifier.weight(1f)) {
                                    Text("Version", fontSize = 12.sp, color = Penumbra.Text)
                                }
                                IconButton(onClick = { pendingDelete = inst }) {
                                    Icon(Icons.Rounded.DeleteOutline, contentDescription = "Delete", tint = Penumbra.Danger)
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    pendingDelete?.let { inst ->
        AlertDialog(
            onDismissRequest = { pendingDelete = null },
            containerColor = Penumbra.Panel,
            title = { Text("Delete Instance?", fontWeight = FontWeight.Bold) },
            text = {
                Text(
                    "Remove \"${inst.name}\" (${inst.mcVersion}) and all of its files? This cannot be undone.",
                    color = Penumbra.Muted,
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        pendingDelete = null
                        onDelete(inst)
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = Penumbra.Danger, contentColor = Color.White),
                ) {
                    Text("Delete")
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingDelete = null }) { Text("Cancel") }
            },
        )
    }
}

@Composable
fun ModsScreen(inst: InstanceItem?, onGoInstances: () -> Unit, onToast: (String) -> Unit) {
    if (inst == null) {
        Column(
            Modifier.fillMaxSize().padding(24.dp),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text("Pick an instance first", fontWeight = FontWeight.Bold, fontSize = 16.sp)
            Spacer(Modifier.height(10.dp))
            Button(onClick = onGoInstances) { Text("Go to Instances") }
        }
        return
    }
    val scope = rememberCoroutineScope()
    var subTab by remember { mutableStateOf("installed") }
    var mods by remember { mutableStateOf<List<ModItem>>(emptyList()) }
    var source by remember { mutableStateOf("modrinth") }
    var query by remember { mutableStateOf("") }
    var hits by remember { mutableStateOf<List<SearchHitItem>>(emptyList()) }
    var loading by remember { mutableStateOf(false) }
    var installingIds by remember { mutableStateOf(setOf<String>()) }

    fun refreshMods() {
        scope.launch {
            try {
                mods = withContext(Dispatchers.IO) {
                    NativeBridge.parseMods(NativeBridge.listMods(inst.id))
                }
            } catch (e: Exception) {
                onToast(e.message ?: "Could not load mods")
            }
        }
    }

    fun runSearch() {
        scope.launch {
            loading = true
            try {
                hits = withContext(Dispatchers.IO) {
                    NativeBridge.parseSearchHits(
                        NativeBridge.searchMods(source, query, inst.mcVersion, inst.loader, "downloads", 0)
                    )
                }
            } catch (e: Exception) {
                onToast(e.message ?: "Search failed")
            } finally {
                loading = false
            }
        }
    }

    LaunchedEffect(inst.id) { refreshMods() }
    LaunchedEffect(subTab, source) {
        if (subTab == "browse") runSearch()
    }

    val installedKeys = remember(mods) {
        buildSet {
            for (m in mods) {
                m.projectId?.let { add(it); if (it.startsWith("cf:")) add(it.removePrefix("cf:")) }
                add(normModKey(m.title))
            }
        }
    }

    Column(Modifier.fillMaxSize().padding(14.dp)) {
        Text("${inst.name} · ${inst.mcVersion} (${inst.loader})", color = Penumbra.Muted, fontSize = 12.sp)
        Spacer(Modifier.height(8.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(selected = subTab == "installed", onClick = { subTab = "installed" }, label = { Text("Installed (${mods.size})") })
            FilterChip(selected = subTab == "browse", onClick = { subTab = "browse" }, label = { Text("Browse") })
        }
        Spacer(Modifier.height(8.dp))

        if (subTab == "installed") {
            LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(mods, key = { it.filename }) { m ->
                    Surface(color = Penumbra.Panel, shape = RoundedCornerShape(12.dp), border = BorderStroke(1.dp, Penumbra.Border)) {
                        Row(Modifier.fillMaxWidth().padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(m.title, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text("${m.versionNumber ?: "local"} · ${fmtBytes(m.size)}", color = Penumbra.Muted, fontSize = 11.sp)
                            }
                            Switch(
                                checked = m.enabled,
                                onCheckedChange = { en ->
                                    scope.launch {
                                        try {
                                            withContext(Dispatchers.IO) {
                                                NativeBridge.ensureOk(NativeBridge.setModEnabled(inst.id, m.filename, en))
                                            }
                                            refreshMods()
                                        } catch (e: Exception) {
                                            onToast(e.message ?: "Error")
                                        }
                                    }
                                },
                            )
                            IconButton(onClick = {
                                scope.launch {
                                    try {
                                        withContext(Dispatchers.IO) {
                                            NativeBridge.ensureOk(NativeBridge.removeMod(inst.id, m.filename))
                                        }
                                        refreshMods()
                                    } catch (e: Exception) {
                                        onToast(e.message ?: "Remove failed")
                                    }
                                }
                            }) {
                                Icon(Icons.Rounded.DeleteOutline, null, tint = Penumbra.Danger)
                            }
                        }
                    }
                }
            }
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                FilterChip(selected = source == "modrinth", onClick = { source = "modrinth" }, label = { Text("Modrinth") })
                FilterChip(selected = source == "curseforge", onClick = { source = "curseforge" }, label = { Text("CurseForge") })
            }
            Spacer(Modifier.height(6.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it },
                    placeholder = { Text("Search mods...", color = Penumbra.Muted) },
                    singleLine = true,
                    modifier = Modifier.weight(1f),
                )
                Button(
                    onClick = { runSearch() },
                    colors = ButtonDefaults.buttonColors(containerColor = Penumbra.Accent, contentColor = Penumbra.AccentInk),
                ) {
                    Icon(Icons.Rounded.Search, null)
                }
            }
            Spacer(Modifier.height(8.dp))
            if (loading) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = Penumbra.Accent)
                }
            } else {
                LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(hits, key = { it.projectId }) { h ->
                        val have = installedKeys.contains(h.projectId) ||
                            installedKeys.contains(normModKey(h.title)) ||
                            installedKeys.contains(normModKey(h.slug))
                        Surface(color = Penumbra.Panel, shape = RoundedCornerShape(12.dp), border = BorderStroke(1.dp, Penumbra.Border)) {
                            Row(Modifier.fillMaxWidth().padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                                Column(Modifier.weight(1f)) {
                                    Text(h.title, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    Text(h.description, color = Penumbra.Muted, fontSize = 11.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                }
                                Spacer(Modifier.width(8.dp))
                                val installKey = "$source:${inst.id}:${h.projectId}"
                                val installing = installKey in installingIds
                                Button(
                                    enabled = !have && !installing,
                                    onClick = {
                                        if (installKey in installingIds) return@Button
                                        installingIds = installingIds + installKey
                                        scope.launch {
                                            try {
                                                onToast("Installing ${h.title}...")
                                                withContext(Dispatchers.IO) {
                                                    NativeBridge.ensureOk(NativeBridge.installMod(source, inst.id, h.projectId))
                                                }
                                                refreshMods()
                                                onToast("Installed ${h.title}")
                                            } catch (e: Exception) {
                                                onToast(e.message ?: "Install failed")
                                            } finally {
                                                installingIds = installingIds - installKey
                                            }
                                        }
                                    },
                                ) {
                                    Text(if (have) "Installed" else if (installing) "Installing..." else "Install", fontSize = 12.sp)
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    pendingDelete?.let { inst ->
        AlertDialog(
            onDismissRequest = { pendingDelete = null },
            containerColor = Penumbra.Panel,
            title = { Text("Delete Instance?", fontWeight = FontWeight.Bold) },
            text = {
                Text(
                    "Remove \"${inst.name}\" (${inst.mcVersion}) and all of its files? This cannot be undone.",
                    color = Penumbra.Muted,
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        pendingDelete = null
                        onDelete(inst)
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = Penumbra.Danger, contentColor = Color.White),
                ) {
                    Text("Delete")
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingDelete = null }) { Text("Cancel") }
            },
        )
    }
}

@Composable
fun SettingsScreen(
    accounts: AccountsState,
    usage: List<UsageItem>,
    onAddAccount: (String) -> Unit,
    onSetActive: (String) -> Unit,
) {
    var username by remember { mutableStateOf("") }
    LazyColumn(Modifier.fillMaxSize().padding(14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            Surface(color = Penumbra.Panel, shape = RoundedCornerShape(14.dp), border = BorderStroke(1.dp, Penumbra.Border)) {
                Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("OFFLINE ACCOUNTS", color = Penumbra.Accent, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        OutlinedTextField(
                            value = username,
                            onValueChange = { username = it },
                            placeholder = { Text("Player username") },
                            singleLine = true,
                            modifier = Modifier.weight(1f),
                        )
                        Button(onClick = {
                            if (username.isNotBlank()) {
                                onAddAccount(username.trim())
                                username = ""
                            }
                        }) {
                            Text("Add")
                        }
                    }
                    accounts.accounts.forEach { acc ->
                        val active = acc.id == accounts.active
                        Row(
                            Modifier.fillMaxWidth().clickable { onSetActive(acc.id) }.padding(vertical = 6.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(acc.username, fontWeight = if (active) FontWeight.Bold else FontWeight.Normal)
                            if (active) Text("Active", color = Penumbra.Ok, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                        }
                    }
                }
            }
        }
        item {
            Surface(color = Penumbra.Panel, shape = RoundedCornerShape(14.dp), border = BorderStroke(1.dp, Penumbra.Border)) {
                Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("STORAGE BREAKDOWN", color = Penumbra.Accent, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                    if (usage.isEmpty()) {
                        Text("No data yet", color = Penumbra.Muted, fontSize = 12.sp)
                    } else {
                        usage.take(6).forEach { u ->
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                                Text(u.name, color = Penumbra.Text, fontSize = 13.sp)
                                Text(fmtBytes(u.bytes), color = Penumbra.Muted, fontSize = 13.sp)
                            }
                        }
                    }
                }
            }
        }
    }

    pendingDelete?.let { inst ->
        AlertDialog(
            onDismissRequest = { pendingDelete = null },
            containerColor = Penumbra.Panel,
            title = { Text("Delete Instance?", fontWeight = FontWeight.Bold) },
            text = {
                Text(
                    "Remove \"${inst.name}\" (${inst.mcVersion}) and all of its files? This cannot be undone.",
                    color = Penumbra.Muted,
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        pendingDelete = null
                        onDelete(inst)
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = Penumbra.Danger, contentColor = Color.White),
                ) {
                    Text("Delete")
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingDelete = null }) { Text("Cancel") }
            },
        )
    }
}

@Composable
fun CreateInstanceDialog(
    versions: List<String>,
    onDismiss: () -> Unit,
    onCreate: (String, String, String, String) -> Unit,
) {
    var name by remember { mutableStateOf("") }
    var mc by remember { mutableStateOf(versions.firstOrNull() ?: "1.21.4") }
    var loader by remember { mutableStateOf("fabric") }
    var group by remember { mutableStateOf("") }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Penumbra.Panel,
        title = { Text("Create Instance", fontWeight = FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text("Instance name") },
                    singleLine = true,
                )
                Text("Loader", color = Penumbra.Muted, fontSize = 12.sp)
                LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(listOf("vanilla", "fabric", "quilt", "forge", "neoforge")) { l ->
                        FilterChip(selected = loader == l, onClick = { loader = l }, label = { Text(l) })
                    }
                }
                Text("Minecraft version", color = Penumbra.Muted, fontSize = 12.sp)
                LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(versions) { v ->
                        FilterChip(selected = mc == v, onClick = { mc = v }, label = { Text(v) })
                    }
                }
            }
        },
        confirmButton = {
            Button(
                enabled = name.isNotBlank(),
                onClick = { onCreate(name.trim(), mc, loader, group) },
            ) { Text("Create") }
        },
        dismissButton = {
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                if (plan != null) {
                    TextButton(enabled = !busy, onClick = { plan = null }) { Text("Back") }
                }
                TextButton(enabled = !busy, onClick = onDismiss) { Text("Cancel") }
            }
        },
    )
}

@Composable
fun VersionSwitchDialog(
    inst: InstanceItem,
    versions: List<String>,
    onDismiss: () -> Unit,
    onApplied: (String) -> Unit,
    onError: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var targetMc by remember { mutableStateOf(inst.mcVersion) }
    var targetLoader by remember { mutableStateOf(inst.loader) }
    var plan by remember { mutableStateOf<MigrationPlan?>(null) }
    var asCopy by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        containerColor = Penumbra.Panel,
        title = { Text("Switch Version", fontWeight = FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (plan == null) {
                    Text("Target Version", color = Penumbra.Muted, fontSize = 12.sp)
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        items(versions) { v ->
                            FilterChip(selected = targetMc == v, onClick = { targetMc = v }, label = { Text(v) })
                        }
                    }
                    Text("Loader", color = Penumbra.Muted, fontSize = 12.sp)
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        items(listOf("vanilla", "fabric", "quilt", "forge", "neoforge")) { l ->
                            FilterChip(selected = targetLoader == l, onClick = { targetLoader = l }, label = { Text(l) })
                        }
                    }
                } else {
                    val p = plan!!
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        FilterChip(selected = asCopy, onClick = { asCopy = true }, label = { Text("Convert a copy") })
                        FilterChip(selected = !asCopy, onClick = { asCopy = false }, label = { Text("Convert original") })
                    }
                    Text("Compatible mods: ${p.compatible.size}", color = Penumbra.Ok, fontSize = 12.sp)
                    if (p.incompatible.isNotEmpty()) {
                        Text("Incompatible (moved to backup): ${p.incompatible.size}", color = Penumbra.Danger, fontSize = 12.sp)
                    }
                }
            }
        },
        confirmButton = {
            Button(
                enabled = !busy,
                onClick = {
                    scope.launch {
                        busy = true
                        try {
                            if (plan == null) {
                                plan = withContext(Dispatchers.IO) {
                                    NativeBridge.parseMigrationPlan(
                                        NativeBridge.planVersionChange(inst.id, targetMc, targetLoader)
                                    )
                                }
                            } else {
                                withContext(Dispatchers.IO) {
                                    NativeBridge.ensureOk(
                                        NativeBridge.applyVersionChange(inst.id, targetMc, targetLoader, plan!!.rawJson, asCopy)
                                    )
                                }
                                onApplied("Converted to $targetMc ($targetLoader)")
                            }
                        } catch (e: Exception) {
                            onError(e.message ?: "Version switch failed")
                        } finally {
                            busy = false
                        }
                    }
                },
            ) {
                Text(if (busy) "Working..." else if (plan == null) "Check Mods" else "Confirm")
            }
        },
        dismissButton = {
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                if (plan != null) {
                    TextButton(enabled = !busy, onClick = { plan = null }) { Text("Back") }
                }
                TextButton(enabled = !busy, onClick = onDismiss) { Text("Cancel") }
            }
        },
    )
}
