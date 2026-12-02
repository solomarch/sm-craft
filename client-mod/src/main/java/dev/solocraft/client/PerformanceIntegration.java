package dev.solocraft.client;

import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.option.CloudRenderMode;
import net.minecraft.client.option.SimpleOption;

import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.List;

/** Brings live FPS tuning, optimization mod detection, and Max FPS profiles into SM Craft Client. */
public final class PerformanceIntegration {
    private static final String[][] MODS = {
        {"sodium", "Sodium"}, {"sodium-extra", "Sodium Extra"}, {"lithium", "Lithium"},
        {"ferritecore", "FerriteCore"}, {"entityculling", "EntityCulling"},
        {"moreculling", "More Culling"}, {"immediatelyfast", "ImmediatelyFast"}, {"dynamic_fps", "Dynamic FPS"}
    };

    private static List<String> cachedMods;
    private static String cachedModSummary;
    private static boolean hasDynamicFps;
    private static Method setValueMethod;
    private static boolean setValueSearched;

    private PerformanceIntegration() {}

    private static void ensureModCache() {
        if (cachedMods != null) return;
        List<String> found = new ArrayList<>();
        try {
            FabricLoader loader = FabricLoader.getInstance();
            hasDynamicFps = loader.isModLoaded("dynamic_fps");
            for (String[] mod : MODS) {
                if (loader.isModLoaded(mod[0])) found.add(mod[1]);
            }
        } catch (Throwable ignored) {}
        cachedMods = List.copyOf(found);
        cachedModSummary = found.isEmpty() ? "Vanilla pipeline" : String.join(", ", found);
    }

    public static List<String> installedOptimizationMods() {
        ensureModCache();
        return cachedMods;
    }

    public static String optimizationSummary() {
        ensureModCache();
        return cachedModSummary;
    }

    public static boolean hasDynamicFps() {
        ensureModCache();
        return hasDynamicFps;
    }

    public static int optimizationModCount() { return installedOptimizationMods().size(); }
    public static int optimizationModTotal() { return MODS.length; }

    /**
     * Calls SimpleOption.setValue(T) by signature so change callbacks (and Sodium sync) fire live
     * across obfuscated/intermediary builds; falls back to raw field write if rejected.
     */
    @SuppressWarnings({"unchecked", "rawtypes"})
    public static void setOption(Object opt, Object value, boolean invokeCallbacks) {
        if (opt == null || value == null) return;
        if (invokeCallbacks) {
            if (!setValueSearched) {
                setValueSearched = true;
                for (Method m : SimpleOption.class.getMethods()) {
                    if (!Modifier.isStatic(m.getModifiers())
                            && m.getReturnType() == void.class
                            && m.getParameterCount() == 1
                            && m.getParameterTypes()[0] == Object.class) {
                        setValueMethod = m;
                        break;
                    }
                }
            }
            if (setValueMethod != null) {
                try {
                    setValueMethod.invoke(opt, value);
                    return;
                } catch (Throwable ignored) {}
            }
        }
        try {
            Gfx.rawSet(opt, value);
        } catch (Throwable ignored) {}
    }

    public static Object getOptionValue(Object opt) {
        if (opt == null) return null;
        if (opt instanceof SimpleOption<?> so) return so.getValue();
        try {
            return Gfx.rawGet(opt);
        } catch (Throwable t) {
            return null;
        }
    }

    /**
     * Applies safe, non-degrading Max FPS video settings + heap cleanup:
     * never raises view/simulation/entity distances or locks FPS below Unlimited.
     */
    public static String applyMaxFpsProfile(MinecraftClient mc) {
        if (mc == null || mc.options == null) return "Join or load the client first.";
        List<String> applied = new ArrayList<>(), skipped = new ArrayList<>();

        setBoolIfChanged(mc.options.getEnableVsync(), "VSync OFF", false, applied, skipped);
        setMaxNumericIfLower(mc.options.getMaxFps(), "FPS Unlimited", 260, applied, skipped);
        setBoolIfChanged(mc.options.getAo(), "AO OFF", false, applied, skipped);
        setBoolIfChanged(mc.options.getEntityShadows(), "Shadows OFF", false, applied, skipped);
        setCapNumericIfHigher(mc.options.getEntityDistanceScaling(), "Entities <=55%", 0.55, applied, skipped);
        setCapNumericIfHigher(mc.options.getBiomeBlendRadius(), "Biome blend <=1", 1, applied, skipped);
        try {
            if (getOptionValue(mc.options.getCloudRenderMode()) != CloudRenderMode.OFF) {
                setOption(mc.options.getCloudRenderMode(), CloudRenderMode.OFF, true);
                applied.add("Clouds OFF");
            }
        } catch (Throwable t) {
            setEnum(mc.options.getCloudRenderMode(), "Clouds OFF", "OFF", applied, skipped);
        }
        setEnumIfNot(mc.options.getParticles(), "Particles Minimal", "MINIMAL", applied, skipped);

        try { mc.options.write(); } catch (Throwable ignored) { skipped.add("save options"); }

        Runtime rt = Runtime.getRuntime();
        long before = (rt.totalMemory() - rt.freeMemory()) >> 20;
        System.gc();
        long after = (rt.totalMemory() - rt.freeMemory()) >> 20;
        long freed = Math.max(0L, before - after);

        String changes = applied.isEmpty() ? "already maxed" : String.join(", ", applied);
        String result = "Optimized (" + changes + ") & freed " + freed + " MB heap (" + after + " MB used).";
        if (!skipped.isEmpty()) result += " Skipped: " + String.join(", ", skipped) + ".";
        return result;
    }

    private static void setBoolIfChanged(SimpleOption<Boolean> opt, String label, boolean target,
                                         List<String> applied, List<String> skipped) {
        try {
            if (Boolean.valueOf(target).equals(getOptionValue(opt))) return;
            setOption(opt, target, true);
            applied.add(label);
        } catch (Throwable t) {
            skipped.add(label);
        }
    }

    private static void setCapNumericIfHigher(SimpleOption<?> opt, String label, double maxWanted,
                                              List<String> applied, List<String> skipped) {
        try {
            Object cur = getOptionValue(opt);
            if (!(cur instanceof Number number) || number.doubleValue() <= maxWanted + 0.001) return;
            setOption(opt, boxNumber(cur, maxWanted), true);
            applied.add(label);
        } catch (Throwable t) {
            skipped.add(label);
        }
    }

    private static void setMaxNumericIfLower(SimpleOption<?> opt, String label, double minWanted,
                                             List<String> applied, List<String> skipped) {
        try {
            Object cur = getOptionValue(opt);
            if (!(cur instanceof Number number) || number.doubleValue() >= minWanted) return;
            setOption(opt, boxNumber(cur, minWanted), true);
            applied.add(label);
        } catch (Throwable t) {
            skipped.add(label);
        }
    }

    private static Object boxNumber(Object sample, double v) {
        if (sample instanceof Integer) return (int) Math.round(v);
        if (sample instanceof Long) return Math.round(v);
        if (sample instanceof Float) return (float) v;
        return v;
    }

    public static boolean setEnumIfNot(SimpleOption<?> opt, String label, String target,
                                         List<String> applied, List<String> skipped) {
        try {
            Object value = getOptionValue(opt);
            if (!(value instanceof Enum<?> current)) throw new IllegalStateException("not an enum option");
            if (current.name().equalsIgnoreCase(target) || current.toString().equalsIgnoreCase(target)) return false;
            for (Object candidate : current.getDeclaringClass().getEnumConstants()) {
                if (candidate instanceof Enum<?> e && (e.name().equalsIgnoreCase(target) || e.toString().equalsIgnoreCase(target))) {
                    setOption(opt, candidate, true);
                    if (applied != null) applied.add(label);
                    return true;
                }
            }
            return false;
        } catch (Throwable t) {
            if (skipped != null) skipped.add(label);
            return false;
        }
    }

    public static void setEnum(SimpleOption<?> opt, String label, String target,
                               List<String> applied, List<String> skipped) {
        setEnumIfNot(opt, label, target, applied, skipped);
    }
}
