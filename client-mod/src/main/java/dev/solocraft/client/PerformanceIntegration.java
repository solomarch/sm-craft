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

    private static Method setValueMethod;
    private static boolean setValueSearched;

    private PerformanceIntegration() {}

    public static List<String> installedOptimizationMods() {
        List<String> found = new ArrayList<>();
        for (String[] mod : MODS) if (FabricLoader.getInstance().isModLoaded(mod[0])) found.add(mod[1]);
        return found;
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

    /** Applies and saves Max FPS settings cleanly using Loom-remapped getters so it works in production. */
    public static String applyMaxFpsProfile(MinecraftClient mc) {
        if (mc == null || mc.options == null) return "Join or load the client first.";
        List<String> applied = new ArrayList<>(), skipped = new ArrayList<>();

        setNumeric(mc.options.getViewDistance(), "Render distance", 12, true, applied, skipped);
        setNumeric(mc.options.getSimulationDistance(), "Simulation distance", 12, true, applied, skipped);
        setEnum(mc.options.getParticles(), "Particles", "MINIMAL", applied, skipped);
        try {
            setOption(mc.options.getCloudRenderMode(), CloudRenderMode.OFF, true);
            applied.add("Clouds");
        } catch (Throwable t) {
            setEnum(mc.options.getCloudRenderMode(), "Clouds", "OFF", applied, skipped);
        }
        setNumeric(mc.options.getEntityDistanceScaling(), "Entity distance", 0.65, false, applied, skipped);
        setBool(mc.options.getEntityShadows(), "Entity shadows", false, applied, skipped);
        setBool(mc.options.getAo(), "Ambient occlusion", false, applied, skipped);
        setNumeric(mc.options.getBiomeBlendRadius(), "Biome blend", 1, false, applied, skipped);
        setBool(mc.options.getEnableVsync(), "VSync", false, applied, skipped);
        setNumeric(mc.options.getMaxFps(), "FPS limit", 260, false, applied, skipped);

        try { mc.options.write(); } catch (Throwable ignored) { skipped.add("saving options"); }
        String result = "Applied " + applied.size() + " live Max FPS settings (12+ chunks, fast particles/clouds/shadows/blend).";
        if (!skipped.isEmpty()) result += " Skipped: " + String.join(", ", skipped) + ".";
        return result;
    }

    private static void setNumeric(SimpleOption<?> opt, String label, double wanted, boolean minimum,
                                   List<String> applied, List<String> skipped) {
        try {
            Object cur = getOptionValue(opt);
            if (!(cur instanceof Number number)) throw new IllegalStateException("not numeric");
            double next = minimum ? Math.max(wanted, number.doubleValue()) : wanted;
            Object boxed;
            if (cur instanceof Integer) boxed = (int) Math.round(next);
            else if (cur instanceof Long) boxed = Math.round(next);
            else if (cur instanceof Float) boxed = (float) next;
            else boxed = next;
            setOption(opt, boxed, true);
            applied.add(label);
        } catch (Throwable t) {
            skipped.add(label);
        }
    }

    private static void setBool(SimpleOption<Boolean> opt, String label, boolean next,
                                List<String> applied, List<String> skipped) {
        try {
            setOption(opt, next, true);
            applied.add(label);
        } catch (Throwable t) {
            skipped.add(label);
        }
    }

    public static void setEnum(SimpleOption<?> opt, String label, String target,
                               List<String> applied, List<String> skipped) {
        try {
            Object value = getOptionValue(opt);
            if (!(value instanceof Enum<?> current)) throw new IllegalStateException("not an enum option");
            Object match = null;
            for (Object candidate : current.getDeclaringClass().getEnumConstants()) {
                if (candidate.toString().equalsIgnoreCase(target)) {
                    match = candidate;
                    break;
                }
            }
            if (match == null) throw new IllegalStateException("value unavailable");
            setOption(opt, match, true);
            if (applied != null) applied.add(label);
        } catch (Throwable t) {
            if (skipped != null) skipped.add(label);
        }
    }
}
