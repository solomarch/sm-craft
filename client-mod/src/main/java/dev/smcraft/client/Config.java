package dev.smcraft.client;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import net.fabricmc.loader.api.FabricLoader;

import java.nio.file.AtomicMoveNotSupportedException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Saved to .minecraft/config/smcraft-client.json */
public final class Config {
    public int configVersion = 12;
    public Map<String, Boolean> enabled = new HashMap<>();
    public Map<String, int[]> positions = new HashMap<>();
    public Set<String> favourites = new HashSet<>();
    public float scale = 1.25f;      // HUD size
    public float menuScale = 1.5f;   // size of the menu window
    public boolean shadow = true;
    public boolean background = true;
    public boolean glassHud = true;
    public boolean hudAccentBar = true;
    public float hudOpacity = 0.85f;
    public Map<String, Float> widgetOpacity = new HashMap<>();
    public Map<String, Boolean> widgetAccent = new HashMap<>();
    public String activeProfile = "Custom";
    public boolean snapToGrid = true;
    public boolean cpsPeak = true;
    public boolean smoothKeystrokes = true;
    public boolean dynamicColors = true;
    public boolean armorPercent = false;
    public boolean potionBars = true;
    public boolean targetSticky = true;
    public boolean coordsPortal = true;
    public boolean crosshairReach = true;
    public boolean waypointWorldMarker = true;
    public boolean clock24h = true;
    public boolean freelookToggle = false;
    public boolean perspectiveFront = false;
    public int fullbrightLevel = 16; // 4, 8, 12, 16
    public int zoomLevel = 4;        // 2..10
    public int crossStyle = 0;
    public int crossColor = 0;
    public int crossSize = 6;        // 2..14
    public int timeMode = 0;         // 0=Real, 1=Day, 2=Dawn, 3=Sunset, 4=Midnight, 5=Cycle
    public int weatherMode = 0;      // 0=Real, 1=Clear, 2=Light Rain, 3=Storm, 4=Thunder
    public boolean hideScoreNumbers = true;
    public boolean hideScoreboard = false;
    public float scoreboardScale = 1.00f;  // 0.60..1.30
    public int scoreboardOffsetY = 0;      // -80..80
    public boolean hideBossbar = false;
    public float bossbarScale = 0.85f;     // 0.55..1.15
    public int bossbarOffsetY = 0;         // -8..48
    public boolean sneakFlyUnlock = true;
    public float hurtCamIntensity = 0.0f;  // 0.0..1.0
    public float fireOffset = 0.30f;   // 0.08..0.52
    public float fireScale = 0.85f;    // 0.55..1.00
    public boolean hideFireWithRes = true;
    public float shieldOffset = 0.16f; // 0.05..0.42
    public float shieldScale = 0.88f;  // 0.65..1.00
    public boolean shieldKeepLowBlocking = false;
    public boolean frameBudgetEnabled = true;
    public boolean hudZeroAllocCache = true;
    public boolean smartParticleThrottle = true;
    public int targetFrametimeMs = 16; // 8..33 ms
    public int[] waypoint;
    public String waypointDim = "";
    public List<UserProfile> profiles = new ArrayList<>();

    public static final class UserProfile {
        public String name = "Profile";
        public Map<String, Boolean> enabled = new HashMap<>();
        public Map<String, int[]> positions = new HashMap<>();
        public float scale = 1.25f;
        public float hudOpacity = 0.85f;
        public boolean glassHud = true;
        public boolean hudAccentBar = true;
        public int timeMode = 0;
        public int weatherMode = 0;
        public boolean hideScoreNumbers = true;
        public boolean hideScoreboard = false;
        public boolean hideBossbar = false;
    }

    public static final int MENU_BG = 0xEC09090B;
    public static final int MENU_SIDEBAR = 0xF2060608;
    public static final int MENU_CARD = 0xD80D0D10;
    public static final int MENU_CARD_HOVER = 0xEC16161C;
    public static final int MENU_HAIRLINE = 0x1AFFFFFF;
    public static final String[] TIME_MODES = {"Real", "Day", "Dawn", "Sunset", "Midnight", "Cycle"};
    public static final long[] TIME_TICKS = {-1L, 6000L, 23200L, 12600L, 18000L, -2L};
    public static final String[] WEATHER_MODES = {"Real", "Clear", "Light Rain", "Storm", "Thunder"};

    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
    private static Config instance = new Config();

    public static Config get() {
        return instance;
    }

    private static Path file() {
        return FabricLoader.getInstance().getConfigDir().resolve("smcraft-client.json");
    }

    private static Path legacyFile() {
        return FabricLoader.getInstance().getConfigDir().resolve("solocraft-client.json");
    }

    public static void load() {
        try {
            Path f = file();
            if (!Files.exists(f) && Files.exists(legacyFile())) {
                f = legacyFile();
            }
            if (Files.exists(f)) {
                Config c = GSON.fromJson(Files.readString(f), Config.class);
                if (c != null) {
                    if (c.enabled == null) c.enabled = new HashMap<>();
                    if (c.positions == null) c.positions = new HashMap<>();
                    if (c.favourites == null) c.favourites = new HashSet<>();
                    if (c.widgetOpacity == null) c.widgetOpacity = new HashMap<>();
                    if (c.widgetAccent == null) c.widgetAccent = new HashMap<>();
                    if (c.profiles == null) c.profiles = new ArrayList<>();
                    if (c.activeProfile == null || c.activeProfile.isEmpty()
                            || "SMP Clean".equals(c.activeProfile) || "PvP Minimal".equals(c.activeProfile)) {
                        c.activeProfile = "Custom";
                    }
                    if (c.hudOpacity < 0.2f || c.hudOpacity > 1.0f) c.hudOpacity = 0.85f;
                    if (c.waypoint != null && c.waypoint.length != 3) c.waypoint = null;
                    if (c.waypointDim == null) c.waypointDim = "";
                    if (c.scale < 0.5f || c.scale > 2.0f) c.scale = 1.25f;
                    if (c.menuScale < 0.8f || c.menuScale > 2.5f) c.menuScale = 1.5f;
                    c.zoomLevel = Math.max(2, Math.min(10, c.zoomLevel == 0 ? 4 : c.zoomLevel));
                    c.crossSize = Math.max(2, Math.min(14, c.crossSize == 0 ? 6 : c.crossSize));
                    c.crossStyle = Math.max(0, Math.min(Features.CROSS_STYLES.length - 1, c.crossStyle));
                    c.crossColor = Math.max(0, Math.min(Features.CROSS_COLORS.length - 1, c.crossColor));
                    c.timeMode = Math.max(0, Math.min(TIME_MODES.length - 1, c.timeMode));
                    c.weatherMode = Math.max(0, Math.min(WEATHER_MODES.length - 1, c.weatherMode));
                    if (c.configVersion < 2) {
                        c.glassHud = true;
                        c.hudAccentBar = true;
                        c.snapToGrid = true;
                        c.hideScoreNumbers = true;
                        c.fireOffset = 0.28f;
                        c.shieldOffset = 0.14f;
                        c.configVersion = 2;
                    }
                    if (c.configVersion < 3) {
                        c.cpsPeak = true;
                        c.smoothKeystrokes = true;
                        c.dynamicColors = true;
                        c.configVersion = 3;
                    }
                    if (c.configVersion < 4) {
                        c.potionBars = true;
                        c.targetSticky = true;
                        c.configVersion = 4;
                    }
                    if (c.configVersion < 5) {
                        c.coordsPortal = true;
                        c.configVersion = 5;
                    }
                    if (c.configVersion < 6) {
                        c.crosshairReach = true;
                        c.configVersion = 6;
                    }
                    if (c.configVersion < 7) {
                        c.waypointWorldMarker = true;
                        c.configVersion = 7;
                    }
                    if (c.configVersion < 8) {
                        c.clock24h = true;
                        c.configVersion = 8;
                    }
                    if (c.configVersion < 9) {
                        c.fullbrightLevel = 16;
                        c.configVersion = 9;
                    }
                    if (c.configVersion < 10) {
                        c.fireScale = 0.85f;
                        c.hideFireWithRes = true;
                        c.shieldScale = 0.88f;
                        c.configVersion = 10;
                    }
                    if (c.configVersion < 11) {
                        c.scoreboardScale = 1.00f;
                        c.bossbarScale = 0.85f;
                        c.sneakFlyUnlock = true;
                        c.hurtCamIntensity = 0.0f;
                        c.configVersion = 11;
                    }
                    if (c.configVersion < 12) {
                        for (String old : new String[]{
                                "fpsboost", "unfocusedfps", "framediagnostics", "memcleaner",
                                "lagspike", "optimizationmods", "particlelimiter", "maxfpsprofile"
                        }) {
                            c.enabled.remove(old);
                            c.positions.remove(old);
                            c.favourites.remove(old);
                        }
                        c.configVersion = 12;
                    }
                    c.fullbrightLevel = Math.max(4, Math.min(16, c.fullbrightLevel == 0 ? 16 : c.fullbrightLevel));
                    c.fireOffset = Math.max(0.08f, Math.min(0.52f, c.fireOffset == 0f ? 0.30f : c.fireOffset));
                    c.fireScale = Math.max(0.55f, Math.min(1.00f, c.fireScale == 0f ? 0.85f : c.fireScale));
                    c.shieldOffset = Math.max(0.05f, Math.min(0.42f, c.shieldOffset == 0f ? 0.16f : c.shieldOffset));
                    c.shieldScale = Math.max(0.65f, Math.min(1.00f, c.shieldScale == 0f ? 0.88f : c.shieldScale));
                    c.scoreboardScale = Math.max(0.60f, Math.min(1.30f, c.scoreboardScale == 0f ? 1.00f : c.scoreboardScale));
                    c.scoreboardOffsetY = Math.max(-80, Math.min(80, c.scoreboardOffsetY));
                    c.bossbarScale = Math.max(0.55f, Math.min(1.15f, c.bossbarScale == 0f ? 0.85f : c.bossbarScale));
                    c.bossbarOffsetY = Math.max(-8, Math.min(48, c.bossbarOffsetY));
                    c.hurtCamIntensity = Math.max(0.0f, Math.min(1.0f, c.hurtCamIntensity));
                    c.targetFrametimeMs = Math.max(8, Math.min(33, c.targetFrametimeMs == 0 ? 16 : c.targetFrametimeMs));
                    instance = c;
                }
            }
        } catch (Exception e) {
            SoloClient.LOG.warn("Could not read config, using defaults: {}", e.toString());
        }
    }

    public static void save() {
        Path target = file();
        Path tmp = target.resolveSibling(target.getFileName().toString() + ".tmp");
        try {
            Path parent = target.getParent();
            if (parent != null) Files.createDirectories(parent);
            Files.writeString(tmp, GSON.toJson(instance));
            try {
                Files.move(tmp, target, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
            } catch (AtomicMoveNotSupportedException ignored) {
                Files.move(tmp, target, StandardCopyOption.REPLACE_EXISTING);
            }
        } catch (Exception e) {
            try { Files.deleteIfExists(tmp); } catch (Exception ignored) {}
            SoloClient.LOG.warn("Could not save config: {}", e.toString());
        }
    }

    public boolean waypointMatchesWorld(net.minecraft.client.MinecraftClient mc) {
        if (waypoint == null) return false;
        if (waypointDim == null || waypointDim.isEmpty()) return true;
        return mc != null && mc.world != null
                && waypointDim.equals(mc.world.getRegistryKey().getValue().toString());
    }

    public int accentColor() {
        return 0xFFFFFFFF;
    }

    public int accentWithAlpha(int alpha) {
        return ((alpha & 0xFF) << 24) | 0x00FFFFFF;
    }

    public int glassGlowColor() {
        return 0xFFFFFFFF;
    }

    public float widgetOpacity(String id) {
        if (id == null) return hudOpacity;
        Float v = widgetOpacity.get(id);
        return v != null ? Math.max(0.20f, Math.min(1.0f, v)) : hudOpacity;
    }

    public boolean widgetAccent(String id) {
        if (id == null) return hudAccentBar;
        Boolean v = widgetAccent.get(id);
        return v != null ? v : hudAccentBar;
    }

    public int glassGlowWithAlpha(int alpha) {
        return ((alpha & 0xFF) << 24) | 0x00FFFFFF;
    }

    /** High-contrast ink color on top of solid white accent fills. */
    public int onAccentColor() {
        return 0xFF000000;
    }

    public void saveProfile(String rawName) {
        String name = rawName == null ? "" : rawName.trim();
        if (name.isEmpty()) return;
        UserProfile target = null;
        for (UserProfile p : profiles) {
            if (p.name.equalsIgnoreCase(name)) {
                target = p;
                break;
            }
        }
        if (target == null) {
            target = new UserProfile();
            profiles.add(target);
        }
        target.name = name;
        target.enabled = new HashMap<>(enabled);
        target.positions = new HashMap<>();
        for (Map.Entry<String, int[]> e : positions.entrySet()) {
            if (e.getValue() != null) target.positions.put(e.getKey(), e.getValue().clone());
        }
        target.scale = scale;
        target.hudOpacity = hudOpacity;
        target.glassHud = glassHud;
        target.hudAccentBar = hudAccentBar;
        target.timeMode = timeMode;
        target.weatherMode = weatherMode;
        target.hideScoreNumbers = hideScoreNumbers;
        target.hideScoreboard = hideScoreboard;
        target.hideBossbar = hideBossbar;
        activeProfile = name;
        save();
    }

    public void loadProfile(UserProfile p) {
        if (p == null) return;
        enabled = p.enabled != null ? new HashMap<>(p.enabled) : new HashMap<>();
        positions = new HashMap<>();
        if (p.positions != null) {
            for (Map.Entry<String, int[]> e : p.positions.entrySet()) {
                if (e.getValue() != null) positions.put(e.getKey(), e.getValue().clone());
            }
        }
        scale = Math.max(0.5f, Math.min(2.0f, p.scale <= 0f ? 1.25f : p.scale));
        hudOpacity = Math.max(0.2f, Math.min(1.0f, p.hudOpacity <= 0f ? 0.85f : p.hudOpacity));
        glassHud = p.glassHud;
        hudAccentBar = p.hudAccentBar;
        timeMode = Math.max(0, Math.min(TIME_MODES.length - 1, p.timeMode));
        weatherMode = Math.max(0, Math.min(WEATHER_MODES.length - 1, p.weatherMode));
        hideScoreNumbers = p.hideScoreNumbers;
        hideScoreboard = p.hideScoreboard;
        hideBossbar = p.hideBossbar;
        activeProfile = p.name;
        Features.sync();
        save();
    }

    public boolean renameProfile(int index, String rawName) {
        String name = rawName == null ? "" : rawName.trim();
        if (index < 0 || index >= profiles.size() || name.isEmpty()) return false;
        String old = profiles.get(index).name;
        profiles.get(index).name = name;
        if (old.equals(activeProfile)) activeProfile = name;
        save();
        return true;
    }

    public void deleteProfile(int index) {
        if (index < 0 || index >= profiles.size()) return;
        String removed = profiles.remove(index).name;
        if (removed.equals(activeProfile)) activeProfile = "Custom";
        save();
    }
}
