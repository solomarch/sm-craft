package dev.smcraft.client;

import net.minecraft.client.MinecraftClient;

/**
 * Universal, GPU-agnostic 1%-low frame pacing & allocation-free HUD helper.
 * Smooths sprint/movement spikes across NVIDIA, AMD, and Intel GPUs without
 * hardcoding vendor checks or FPS caps.
 */
public final class FrameOptimizer {
    private static long lastFrameNs;
    private static float lastFrameMs;
    private static boolean movingFast;
    private static int particleTick;
    private static boolean enabled = true;

    private FrameOptimizer() {}

    public static void setEnabled(boolean on) {
        enabled = on;
    }

    public static boolean isEnabled() {
        return enabled;
    }

    public static void onFrameBegin() {
        long now = System.nanoTime();
        if (lastFrameNs != 0L) {
            lastFrameMs = (now - lastFrameNs) / 1_000_000.0f;
        }
        lastFrameNs = now;

        MinecraftClient mc = MinecraftClient.getInstance();
        if (mc != null && mc.player != null) {
            var v = mc.player.getVelocity();
            double horizSq = v.x * v.x + v.z * v.z;
            movingFast = mc.player.isSprinting() || horizSq > 0.045;
        } else {
            movingFast = false;
        }
    }

    public static boolean shouldThrottleParticle() {
        if (!enabled) return false;
        Config cfg = Config.get();
        if (!cfg.frameBudgetEnabled || !cfg.smartParticleThrottle) return false;
        if (lastFrameMs <= cfg.targetFrametimeMs && !movingFast) return false;
        // Skip every 2nd particle during frame spikes or fast movement to stabilize 1% lows.
        return (++particleTick & 1) == 0;
    }

    public static boolean shouldRefreshHud(long lastCheckMs, long nowMs, long intervalMs) {
        if (!enabled || !Config.get().hudZeroAllocCache) return true;
        return nowMs - lastCheckMs >= intervalMs;
    }

    public static float lastFrameMs() {
        return lastFrameMs;
    }
}
