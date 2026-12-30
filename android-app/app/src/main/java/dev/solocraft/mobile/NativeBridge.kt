package dev.solocraft.mobile

import org.json.JSONArray
import org.json.JSONObject

data class InstanceItem(
    val id: String,
    val name: String,
    val mcVersion: String,
    val loader: String,
    val loaderVersion: String,
    val group: String,
    val icon: String,
    val maxRamMb: Int,
    val playTimeSecs: Long,
)

data class ModItem(
    val filename: String,
    val title: String,
    val projectId: String?,
    val versionNumber: String?,
    val size: Long,
    val enabled: Boolean,
    val explicit: Boolean,
)

data class SearchHitItem(
    val projectId: String,
    val slug: String,
    val title: String,
    val description: String,
    val author: String,
    val downloads: Long,
)

data class MigratingModItem(
    val filename: String,
    val title: String,
    val fromVersion: String,
    val toVersionNumber: String,
)

data class IncompatibleModItem(
    val filename: String,
    val title: String,
    val reason: String,
)

data class MigrationPlan(
    val rawJson: String,
    val targetMcVersion: String,
    val targetLoader: String,
    val compatible: List<MigratingModItem>,
    val incompatible: List<IncompatibleModItem>,
)

data class AccountItem(
    val id: String,
    val username: String,
    val kind: String,
)

data class AccountsState(
    val accounts: List<AccountItem>,
    val active: String?,
)

data class UsageItem(
    val name: String,
    val bytes: Long,
)

data class LaunchSpec(
    val instanceId: String,
    val instanceName: String,
    val mcVersion: String,
    val loader: String,
    val javaMajor: Int,
    val mainClass: String,
    val classpathCount: Int,
    val gameDir: String,
    val assetsDir: String,
    val playerName: String,
    val rawJson: String,
)

object NativeBridge {
    init {
        System.loadLibrary("solocraft_bridge")
    }

    external fun init(dataDir: String): String
    external fun listInstances(): String
    external fun createInstance(name: String, mcVersion: String, group: String, loader: String, loaderVersion: String): String
    external fun deleteInstance(id: String): String
    external fun listVersions(): String
    external fun listMods(instId: String): String
    external fun setModEnabled(instId: String, filename: String, enabled: Boolean): String
    external fun removeMod(instId: String, filename: String): String
    external fun searchMods(source: String, query: String, mcVersion: String, loader: String, sort: String, offset: Int): String
    external fun installMod(source: String, instId: String, projectId: String): String
    external fun planVersionChange(instId: String, mcVersion: String, loader: String): String
    external fun applyVersionChange(instId: String, mcVersion: String, loader: String, planJson: String, asCopy: Boolean): String
    external fun listAccounts(): String
    external fun addOfflineAccount(username: String): String
    external fun setActiveAccount(id: String): String
    external fun getSettings(): String
    external fun saveSettings(json: String): String
    external fun storageUsage(): String
    external fun prepareLaunch(instId: String): String
    external fun nativeSetSurface(surface: Any?, width: Int, height: Int): String
    external fun nativeSendInput(kind: Int, code: Int, x: Float, y: Float, down: Boolean)
    external fun nativeIsJvmRunning(): Boolean
    external fun nativeLaunchJvm(runtimeDir: String, specJson: String): String
    external fun nativeDownloadRuntime(abi: String, javaMajor: Int, destDir: String): String

    private fun unwrap(raw: String): JSONObject {
        val obj = JSONObject(raw)
        if (!obj.optBoolean("ok", false)) {
            throw RuntimeException(obj.optString("error", "Unknown error"))
        }
        return obj
    }

    private fun parseInstanceObj(o: JSONObject): InstanceItem = InstanceItem(
        id = o.optString("id"),
        name = o.optString("name"),
        mcVersion = o.optString("mcVersion"),
        loader = o.optString("loader", "vanilla"),
        loaderVersion = o.optString("loaderVersion"),
        group = o.optString("group"),
        icon = o.optString("icon", "#1e3a5f"),
        maxRamMb = o.optInt("maxRamMb", 2048),
        playTimeSecs = o.optLong("playTimeSecs", 0),
    )

    fun parseInstance(raw: String): InstanceItem =
        parseInstanceObj(unwrap(raw).getJSONObject("data"))

    fun parseInstances(raw: String): List<InstanceItem> {
        val arr = unwrap(raw).getJSONArray("data")
        return List(arr.length()) { i -> parseInstanceObj(arr.getJSONObject(i)) }
    }

    fun parseVersions(raw: String): List<String> {
        val arr = unwrap(raw).getJSONArray("data")
        val out = mutableListOf<String>()
        for (i in 0 until arr.length()) {
            val o = arr.getJSONObject(i)
            if (o.optString("kind") == "release") {
                out.add(o.optString("id"))
            }
        }
        return out
    }

    fun parseMods(raw: String): List<ModItem> {
        val arr = unwrap(raw).getJSONArray("data")
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            ModItem(
                filename = o.optString("filename"),
                title = o.optString("title"),
                projectId = if (o.isNull("projectId")) null else o.optString("projectId"),
                versionNumber = if (o.isNull("versionNumber")) null else o.optString("versionNumber"),
                size = o.optLong("size", 0),
                enabled = o.optBoolean("enabled", true),
                explicit = o.optBoolean("explicit", true),
            )
        }
    }

    fun parseSearchHits(raw: String): List<SearchHitItem> {
        val data = unwrap(raw).getJSONObject("data")
        val arr = data.getJSONArray("hits")
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            SearchHitItem(
                projectId = o.optString("projectId"),
                slug = o.optString("slug"),
                title = o.optString("title"),
                description = o.optString("description"),
                author = o.optString("author"),
                downloads = o.optLong("downloads", 0),
            )
        }
    }

    fun parseMigrationPlan(raw: String): MigrationPlan {
        val data = unwrap(raw).getJSONObject("data")
        val compArr = data.optJSONArray("compatible") ?: JSONArray()
        val incArr = data.optJSONArray("incompatible") ?: JSONArray()
        return MigrationPlan(
            rawJson = data.toString(),
            targetMcVersion = data.optString("targetMcVersion"),
            targetLoader = data.optString("targetLoader"),
            compatible = List(compArr.length()) { i ->
                val o = compArr.getJSONObject(i)
                MigratingModItem(
                    filename = o.optString("filename"),
                    title = o.optString("title"),
                    fromVersion = o.optString("fromVersion"),
                    toVersionNumber = o.optString("toVersionNumber"),
                )
            },
            incompatible = List(incArr.length()) { i ->
                val o = incArr.getJSONObject(i)
                IncompatibleModItem(
                    filename = o.optString("filename"),
                    title = o.optString("title"),
                    reason = o.optString("reason"),
                )
            },
        )
    }

    fun parseAccounts(raw: String): AccountsState {
        val data = unwrap(raw).getJSONObject("data")
        val arr = data.optJSONArray("accounts") ?: JSONArray()
        return AccountsState(
            accounts = List(arr.length()) { i ->
                val o = arr.getJSONObject(i)
                AccountItem(
                    id = o.optString("id"),
                    username = o.optString("username"),
                    kind = o.optString("kind"),
                )
            },
            active = if (data.isNull("active")) null else data.optString("active"),
        )
    }

    fun parseUsage(raw: String): List<UsageItem> {
        val arr = unwrap(raw).getJSONArray("data")
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            UsageItem(name = o.optString("name"), bytes = o.optLong("bytes", 0))
        }
    }

    fun parseLaunchSpec(raw: String): LaunchSpec {
        val d = unwrap(raw).getJSONObject("data")
        val cp = d.optJSONArray("classpath") ?: JSONArray()
        return LaunchSpec(
            instanceId = d.optString("instanceId"),
            instanceName = d.optString("instanceName"),
            mcVersion = d.optString("mcVersion"),
            loader = d.optString("loader"),
            javaMajor = d.optInt("javaMajor", 21),
            mainClass = d.optString("mainClass"),
            classpathCount = cp.length(),
            gameDir = d.optString("gameDir"),
            assetsDir = d.optString("assetsDir"),
            playerName = d.optString("playerName"),
            rawJson = d.toString(),
        )
    }

    fun ensureOk(raw: String) {
        unwrap(raw)
    }
}
