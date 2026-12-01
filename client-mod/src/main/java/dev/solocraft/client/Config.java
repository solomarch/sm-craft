package dev.solocraft.client;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import net.fabricmc.loader.api.FabricLoader;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/** Saved to .minecraft/config/solocraft-client.json */
public final class Config {
    public int configVersion = 2;
    public Map<String, Boolean> enabled = new HashMap<>();
    public Map<String, int[]> positions = new HashMap<>();
    public Set<String> favourites = new HashSet<>();
    public float scale = 1.25f;      // HUD size
    public float menuScale = 1.5f;   // size of the menu window
    public boolean shadow = true;
    public boolean background = true;
    public boolean glassHud = true;
    public boolean hudAccentBar = true;
    public boolean snapToGrid = true;
    public int accent = 0;
    public int zoomLevel = 4;        // 2..10
    public int crossStyle = 0;
    public int crossColor = 0;
    public int crossSize = 6;        // 2..14
    public int timeMode = 0;         // 0=Real, 1=Day, 2=Sunset, 3=Midnight
    public int weatherMode = 0;      // 0=Real, 1=Clear, 2=Rain, 3=Thunder
    public boolean hideScoreNumbers = true;
    public boolean hideScoreboard = false;
    public boolean hideBossbar = false;
    public float fireOffset = 0.28f;   // 0.10..0.45
    public float shieldOffset = 0.14f; // 0.05..0.35
    public int[] waypoint;

    public static final int[] ACCENTS = {
        0xFFFF7A45, 0xFF34D399, 0xFF38BDF8, 0xFFA78BFA, 0xFFFB7185, 0xFFFBBF24
    };
    public static final String[] ACCENT_NAMES = {
        "Sunset", "Emerald", "Sky", "Violet", "Rose", "Amber"
    };
    public static final String[] TIME_MODES = {"Real", "Day", "Sunset", "Midnight"};
    public static final long[] TIME_TICKS = {-1L, 6000L, 12500L, 18000L};
    public static final String[] WEATHER_MODES = {"Real", "Clear", "Rain", "Thunder"};

    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
    private static Config instance = new Config();

    public static Config get() {
        return instance;
    }

    private static Path file() {
        return FabricLoader.getInstance().getConfigDir().resolve("solocraft-client.json");
    }

    public static void load() {
        try {
            Path f = file();
            if (Files.exists(f)) {
                Config c = GSON.fromJson(Files.readString(f), Config.class);
                if (c != null) {
                    if (c.enabled == null) c.enabled = new HashMap<>();
                    if (c.positions == null) c.positions = new HashMap<>();
                    if (c.favourites == null) c.favourites = new HashSet<>();
                    if (c.waypoint != null && c.waypoint.length != 3) c.waypoint = null;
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
                    c.fireOffset = Math.max(0.10f, Math.min(0.45f, c.fireOffset == 0f ? 0.28f : c.fireOffset));
                    c.shieldOffset = Math.max(0.05f, Math.min(0.35f, c.shieldOffset == 0f ? 0.14f : c.shieldOffset));
                    if (c.accent < 0 || c.accent >= ACCENTS.length) c.accent = 0;
                    instance = c;
                }
            }
        } catch (Exception e) {
            SoloClient.LOG.warn("Could not read config, using defaults: {}", e.toString());
        }
    }

    public static void save() {
        try {
            Files.writeString(file(), GSON.toJson(instance));
        } catch (Exception e) {
            SoloClient.LOG.warn("Could not save config: {}", e.toString());
        }
    }

    public int accentColor() {
        return ACCENTS[accent];
    }

    public int accentWithAlpha(int alpha) {
        return ((alpha & 0xFF) << 24) | (accentColor() & 0x00FFFFFF);
    }
}
