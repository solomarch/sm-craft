package dev.solocraft.client;

import net.minecraft.client.MinecraftClient;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import org.lwjgl.glfw.GLFW;

import java.lang.ref.WeakReference;
import java.util.ArrayDeque;

/** Counts clicks per second by polling the mouse buttons once per frame. */
public final class Tracker {
    private static final long PULSE_NANOS = 180_000_000L;
    private static final long PEAK_HOLD_MS = 10_000L;
    private static final long COMBO_WINDOW_MS = 2_500L;
    private static final ArrayDeque<Long> LEFT = new ArrayDeque<>();
    private static final ArrayDeque<Long> RIGHT = new ArrayDeque<>();
    private static final double[] HIT_REACH = new double[10];
    private static boolean prevL, prevR;
    private static long lastAttack, lastLeftNs, lastRightNs, peakLeftAt, peakRightAt, lastHitReachAt;
    private static int combo, bestCombo, peakL, peakR, reachIdx, reachCount;
    private static double lastHitReach, sumHitReach;
    private static WeakReference<LivingEntity> stickyTarget;
    private static long stickyTargetAt;

    private Tracker() {}

    public static void update(MinecraftClient mc) {
        long now = System.currentTimeMillis();
        long nowNs = System.nanoTime();
        boolean l = false, r = false;
        if (mc.currentScreen == null && mc.getWindow() != null) {
            long h = mc.getWindow().getHandle();
            l = GLFW.glfwGetMouseButton(h, GLFW.GLFW_MOUSE_BUTTON_LEFT) == GLFW.GLFW_PRESS;
            r = GLFW.glfwGetMouseButton(h, GLFW.GLFW_MOUSE_BUTTON_RIGHT) == GLFW.GLFW_PRESS;
        }
        if (l && !prevL) {
            LEFT.addLast(now);
            lastLeftNs = nowNs;
        }
        if (r && !prevR) {
            RIGHT.addLast(now);
            lastRightNs = nowNs;
        }
        prevL = l;
        prevR = r;
        trim(LEFT, now);
        trim(RIGHT, now);
        if (LEFT.size() >= peakL && !LEFT.isEmpty()) {
            peakL = LEFT.size();
            peakLeftAt = now;
        } else if (now - peakLeftAt > PEAK_HOLD_MS) {
            peakL = LEFT.size();
        }
        if (RIGHT.size() >= peakR && !RIGHT.isEmpty()) {
            peakR = RIGHT.size();
            peakRightAt = now;
        } else if (now - peakRightAt > PEAK_HOLD_MS) {
            peakR = RIGHT.size();
        }
    }

    private static void trim(ArrayDeque<Long> q, long now) {
        while (!q.isEmpty() && now - q.peekFirst() > 1000) q.pollFirst();
    }

    public static int left() { return LEFT.size(); }
    public static int right() { return RIGHT.size(); }
    public static int peakLeft() { return peakL; }
    public static int peakRight() { return peakR; }
    public static boolean leftDown() { return prevL; }
    public static boolean rightDown() { return prevR; }

    /** Returns 0..1 smooth press flash for LMB. */
    public static float leftPulse() {
        if (prevL) return 1f;
        long dt = System.nanoTime() - lastLeftNs;
        return lastLeftNs == 0 || dt >= PULSE_NANOS ? 0f : 1f - (float) dt / PULSE_NANOS;
    }

    /** Returns 0..1 smooth press flash for RMB. */
    public static float rightPulse() {
        if (prevR) return 1f;
        long dt = System.nanoTime() - lastRightNs;
        return lastRightNs == 0 || dt >= PULSE_NANOS ? 0f : 1f - (float) dt / PULSE_NANOS;
    }

    public static void recordAttack() {
        recordAttack(null, 0.0);
    }

    public static void recordAttack(Entity entity) {
        recordAttack(entity, 0.0);
    }

    public static void recordAttack(Entity entity, double reachBlocks) {
        long now = System.currentTimeMillis();
        combo = now - lastAttack <= COMBO_WINDOW_MS ? combo + 1 : 1;
        if (combo > bestCombo) bestCombo = combo;
        lastAttack = now;
        if (reachBlocks > 0.01 && reachBlocks < 12.0) {
            lastHitReach = reachBlocks;
            lastHitReachAt = now;
            if (reachCount == HIT_REACH.length) sumHitReach -= HIT_REACH[reachIdx];
            else reachCount++;
            HIT_REACH[reachIdx] = reachBlocks;
            sumHitReach += reachBlocks;
            reachIdx = (reachIdx + 1) % HIT_REACH.length;
        }
        if (entity instanceof LivingEntity living && living.isAlive()) {
            stickyTarget = new WeakReference<>(living);
            stickyTargetAt = now;
        }
    }

    public static int bestCombo() { return bestCombo; }

    public static float comboRemaining() {
        if (combo() == 0) return 0f;
        long dt = System.currentTimeMillis() - lastAttack;
        return Math.max(0f, Math.min(1f, 1f - dt / (float) COMBO_WINDOW_MS));
    }

    public static float attackPulse() {
        long dt = System.currentTimeMillis() - lastAttack;
        return dt < 0 || dt >= 180L ? 0f : 1f - dt / 180f;
    }

    public static double lastHitReach() { return lastHitReach; }

    public static double avgHitReach() { return reachCount == 0 ? 0.0 : sumHitReach / reachCount; }

    public static boolean hasRecentHitReach(long holdMs) {
        return lastHitReach > 0.01 && (System.currentTimeMillis() - lastHitReachAt) <= holdMs;
    }

    public static void noteTarget(LivingEntity living) {
        if (living != null && living.isAlive()) {
            stickyTarget = new WeakReference<>(living);
            stickyTargetAt = System.currentTimeMillis();
        }
    }

    public static LivingEntity stickyTarget(long holdMs) {
        if (stickyTarget == null) return null;
        LivingEntity e = stickyTarget.get();
        if (e == null || !e.isAlive() || System.currentTimeMillis() - stickyTargetAt > holdMs) {
            return null;
        }
        return e;
    }

    public static float stickyAlpha(long holdMs) {
        long age = System.currentTimeMillis() - stickyTargetAt;
        if (age <= holdMs - 400L) return 1f;
        if (age >= holdMs) return 0f;
        return Math.max(0f, 1f - (age - (holdMs - 400L)) / 400f);
    }

    public static int combo() {
        if (System.currentTimeMillis() - lastAttack > COMBO_WINDOW_MS) combo = 0;
        return combo;
    }
}
