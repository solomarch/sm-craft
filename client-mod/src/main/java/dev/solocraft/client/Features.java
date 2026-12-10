package dev.solocraft.client;

import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.option.KeyBinding;
import org.lwjgl.glfw.GLFW;

/** State and helpers for Zoom, Free Look, Crosshair, and visual/world mixins. */
public final class Features {
    private Features() {}

    public static KeyBinding zoomKey, freeKey, perspectiveKey, waypointKey;

    public static volatile boolean timeChangerOn;
    public static volatile boolean weatherChangerOn;
    public static volatile boolean lowFireOn = true;
    public static volatile boolean lowShieldOn = true;
    public static volatile boolean scoreboardTweaksOn;
    public static volatile boolean bossbarTweaksOn;
    public static volatile boolean shulkerPreviewOn = true;
    public static volatile boolean targetHealthOn = true;
    public static volatile boolean reachDisplayOn = true;
    public static volatile boolean tntTimerOn;
    public static volatile boolean waypointOn;
    public static volatile boolean zoomEnabled = true;
    public static volatile boolean toggleSneakOn;
    public static volatile boolean crosshairEnabled;
    public static volatile boolean bypassTimeOverride;
    public static volatile boolean trackerNeeded = true;

    public static void sync() {
        boolean needTracker = false;
        for (Module m : Modules.ALL) {
            boolean on = m.isEnabled() && !Hud.isBroken(m);
            switch (m.id) {
                case "timechanger" -> timeChangerOn = on;
                case "weatherchanger" -> weatherChangerOn = on;
                case "lowfire" -> lowFireOn = on;
                case "lowshield" -> lowShieldOn = on;
                case "scoreboardtweaks" -> scoreboardTweaksOn = on;
                case "bossbartweaks" -> bossbarTweaksOn = on;
                case "shulkerpreview" -> shulkerPreviewOn = on;
                case "targethealth" -> targetHealthOn = on;
                case "reachdisplay" -> { reachDisplayOn = on; needTracker |= on; }
                case "tnttimer" -> tntTimerOn = on;
                case "waypoint" -> waypointOn = on;
                case "zoom" -> zoomEnabled = on;
                case "togglesneak" -> toggleSneakOn = on;
                case "crosshair" -> crosshairEnabled = on;
                case "cps", "keys", "combo" -> needTracker |= on;
                default -> {}
            }
        }
        trackerNeeded = needTracker || (crosshairEnabled && Config.get().crosshairReach);
    }

    public static final String[] CROSS_STYLES = {"Cross", "Dot", "Plus + dot", "Ring", "Corners"};
    public static final String[] CROSS_COLORS = {"White", "Red", "Green", "Cyan", "Yellow", "Pink"};
    private static final int[] COLORS = {0xFFFFFFFF, 0xFFFF4D4D, 0xFF4DFF6E, 0xFF4DE1FF, 0xFFFFE14D, 0xFFFF7AD9};

    public static boolean held(KeyBinding k, int fallbackCode) {
        if (k == null) return Input.keyDown(fallbackCode);
        if (k.isPressed()) return true;
        // Poll GLFW directly when bound to Left Alt (Linux/Wayland compositors often intercept Alt binds).
        try {
            if (fallbackCode == GLFW.GLFW_KEY_LEFT_ALT && "key.keyboard.left.alt".equals(k.getBoundKeyTranslationKey())) {
                return Input.keyDown(GLFW.GLFW_KEY_LEFT_ALT);
            }
        } catch (Throwable ignored) {}
        return false;
    }

    public static boolean zoomHeld() {
        return held(zoomKey, GLFW.GLFW_KEY_C);
    }

    public static boolean freeHeld() {
        return held(freeKey, GLFW.GLFW_KEY_LEFT_ALT);
    }

    // ---------------- Smooth Zoom (frame-interpolated) ----------------
    private static Object zoomSavedFov, zoomSavedSens;
    private static boolean zoomActive;
    private static float zoomProgress;
    private static long zoomLastNs;

    public static void resetZoom(MinecraftClient mc) {
        try {
            if (mc != null && mc.options != null) {
                if (zoomSavedFov != null) Gfx.rawSet(mc.options.getFov(), zoomSavedFov);
                if (zoomSavedSens != null) Gfx.rawSet(mc.options.getMouseSensitivity(), zoomSavedSens);
            }
        } catch (Throwable ignored) {}
        zoomSavedFov = zoomSavedSens = null;
        zoomActive = false;
        zoomProgress = 0f;
        zoomLastNs = 0L;
    }

    public static void stepZoom(MinecraftClient mc) {
        if (mc == null || mc.player == null || mc.options == null) return;
        boolean want = zoomEnabled && mc.currentScreen == null && zoomHeld();
        if (!want && !zoomActive) return;
        long now = System.nanoTime();
        float dt = zoomLastNs == 0L ? 0.016f : Math.min(0.1f, (now - zoomLastNs) / 1_000_000_000f);
        zoomLastNs = now;

        float target = want ? 1f : 0f;
        if (want && !zoomActive) {
            try {
                zoomSavedFov = Gfx.rawGet(mc.options.getFov());
                zoomSavedSens = Gfx.rawGet(mc.options.getMouseSensitivity());
                zoomActive = true;
            } catch (Throwable ignored) {
                return;
            }
        }
        if (!zoomActive) return;

        float speed = want ? 16f : 14f;
        zoomProgress += (target - zoomProgress) * Math.min(1f, dt * speed);
        if (Math.abs(target - zoomProgress) < 0.004f) zoomProgress = target;

        try {
            if (zoomProgress <= 0f && !want) {
                resetZoom(mc);
                return;
            }
            // Smooth cubic ease-out curve for crisp, non-jarring FOV transition
            float inv = 1f - zoomProgress;
            float eased = 1f - inv * inv * inv;
            int baseFov = ((Integer) zoomSavedFov);
            double baseSens = ((Double) zoomSavedSens);
            int targetFov = Math.max(5, baseFov / Math.max(2, Config.get().zoomLevel));
            int curFov = Math.max(5, Math.round(baseFov + (targetFov - baseFov) * eased));
            double curSens = baseSens / (1.0 + (Config.get().zoomLevel - 1.0) * eased);
            Gfx.rawSet(mc.options.getFov(), Integer.valueOf(curFov));
            Gfx.rawSet(mc.options.getMouseSensitivity(), Double.valueOf(curSens));
        } catch (Throwable t) {
            resetZoom(mc);
        }
    }

    // ---------------- Free Look ----------------
    public static volatile boolean freeActive;
    public static float freeYaw, freePitch;
    private static net.minecraft.client.option.Perspective savedPerspective;

    /** Starts Free Look: camera goes to third person behind the player and then orbits freely. */
    public static void freeBegin(MinecraftClient mc) {
        freeYaw = mc.player.getYaw();
        freePitch = mc.player.getPitch();
        try {
            savedPerspective = mc.options.getPerspective();
            if (savedPerspective.isFirstPerson() || savedPerspective.isFrontView()) {
                mc.options.setPerspective(net.minecraft.client.option.Perspective.THIRD_PERSON_BACK);
            } else {
                savedPerspective = null; // already third person back: leave it alone afterwards
            }
        } catch (Throwable t) {
            savedPerspective = null;
        }
        freeActive = true;
    }

    /** Ends Free Look and puts the view back the way it was. */
    public static void freeEnd(MinecraftClient mc) {
        freeActive = false;
        try {
            if (savedPerspective != null && mc != null) mc.options.setPerspective(savedPerspective);
        } catch (Throwable ignored) {
        }
        savedPerspective = null;
    }

    public static boolean freeLookOn() {
        return freeActive;
    }

    /** Called by the mouse-movement mixin: turns only the camera. */
    public static void freeLookMouse(double dx, double dy) {
        freeYaw += (float) dx * 0.15f;
        freePitch = Math.max(-90f, Math.min(90f, freePitch + (float) dy * 0.15f));
    }

    // ---------------- Crosshair & Reach Indications ----------------
    private enum TargetRange { NONE, APPROACH, IN_RANGE }

    private static TargetRange cachedRange = TargetRange.NONE;
    private static long lastProbeNs;

    public static boolean crosshairOn() {
        return crosshairEnabled;
    }

    public static boolean reachOverlayOn() {
        return Config.get().crosshairReach && (reachDisplayOn || crosshairEnabled);
    }

    private static TargetRange probeTargetRange(MinecraftClient mc) {
        if (!Config.get().crosshairReach || mc.player == null || mc.world == null) return TargetRange.NONE;
        long now = System.nanoTime();
        if (now - lastProbeNs < 50_000_000L) return cachedRange;
        lastProbeNs = now;
        if (mc.crosshairTarget instanceof net.minecraft.util.hit.EntityHitResult hit
                && hit.getEntity() instanceof net.minecraft.entity.LivingEntity living && living.isAlive()) {
            double d = mc.player.getEyePos().distanceTo(hit.getPos());
            cachedRange = d <= 3.05 ? TargetRange.IN_RANGE : TargetRange.APPROACH;
            return cachedRange;
        }
        // Extended 6-block look raycast (respecting closer solid blocks) to indicate entities just outside melee reach
        var eye = mc.player.getEyePos();
        var dir = mc.player.getRotationVec(1.0f);
        double maxDist = 6.0;
        if (mc.crosshairTarget != null && !mc.crosshairTarget.getType().name().equals("MISS")) {
            maxDist = Math.min(maxDist, eye.distanceTo(mc.crosshairTarget.getPos()));
        }
        if (maxDist <= 0.2) {
            cachedRange = TargetRange.NONE;
            return TargetRange.NONE;
        }
        var end = eye.add(dir.multiply(maxDist));
        var box = mc.player.getBoundingBox().stretch(dir.multiply(maxDist)).expand(1.0);
        double bestDist = maxDist;
        boolean found = false;
        for (var e : mc.world.getOtherEntities(mc.player, box,
                ent -> ent instanceof net.minecraft.entity.LivingEntity le && le.isAlive() && !ent.isSpectator() && !ent.isInvisibleTo(mc.player))) {
            var opt = e.getBoundingBox().expand(0.1).raycast(eye, end);
            if (opt.isPresent()) {
                double d = eye.distanceTo(opt.get());
                if (d < bestDist) {
                    bestDist = d;
                    found = true;
                }
            }
        }
        cachedRange = !found ? TargetRange.NONE : (bestDist <= 3.05 ? TargetRange.IN_RANGE : TargetRange.APPROACH);
        return cachedRange;
    }

    public static void drawCrosshair(DrawContext c) {
        MinecraftClient mc = MinecraftClient.getInstance();
        if (mc.currentScreen != null || mc.options.hudHidden) return;
        if (!mc.options.getPerspective().isFirstPerson()) return;
        Config cfg = Config.get();
        int cx = c.getScaledWindowWidth() / 2, cy = c.getScaledWindowHeight() / 2;
        TargetRange range = probeTargetRange(mc);
        float pulse = cfg.crosshairReach ? Tracker.attackPulse() : 0f;

        int col = COLORS[cfg.crossColor];
        int gap = 2;
        if (range == TargetRange.IN_RANGE) {
            col = 0xFF34D399;
            gap = 1;
        } else if (range == TargetRange.APPROACH) {
            col = 0xFFFBBF24;
            gap = 3;
        }
        if (pulse > 0.05f) {
            col = Hud.lerpColor(col, 0xFFFFFFFF, pulse);
        }

        int out = 0xAA000000, s = cfg.crossSize;
        switch (cfg.crossStyle) {
            case 1 -> dot(c, cx, cy, 1, col, out);
            case 2 -> {
                arms(c, cx, cy, gap + 1, s, col, out);
                dot(c, cx, cy, 0, col, out);
            }
            case 3 -> {
                int r = Math.max(3, s - (range == TargetRange.IN_RANGE ? 2 : 1));
                Gfx.border(c, cx - r - 1, cy - r - 1, 2 * r + 3, 2 * r + 3, out);
                Gfx.border(c, cx - r, cy - r, 2 * r + 1, 2 * r + 1, col);
            }
            case 4 -> {
                int span = s + (range == TargetRange.APPROACH ? 2 : range == TargetRange.IN_RANGE ? -1 : 0);
                for (int sx = -1; sx <= 1; sx += 2) {
                    for (int sy = -1; sy <= 1; sy += 2) {
                        int x = cx + sx * span, y = cy + sy * span;
                        int hx1 = Math.min(x, x - sx * 3), hx2 = Math.max(x, x - sx * 3) + 1;
                        int vy1 = Math.min(y, y - sy * 3), vy2 = Math.max(y, y - sy * 3) + 1;
                        c.fill(hx1, y, hx2, y + 1, col);
                        c.fill(x, vy1, x + 1, vy2, col);
                    }
                }
            }
            default -> arms(c, cx, cy, gap, s, col, out);
        }
        drawReachSignals(c, cx, cy, range, pulse);
    }

    /** Renders subtle target reach lock brackets & X hitmarker around vanilla crosshair when Custom Crosshair is off. */
    public static void drawVanillaReachOverlay(DrawContext c) {
        MinecraftClient mc = MinecraftClient.getInstance();
        if (mc.currentScreen != null || mc.options.hudHidden) return;
        if (!mc.options.getPerspective().isFirstPerson()) return;
        TargetRange range = probeTargetRange(mc);
        float pulse = Tracker.attackPulse();
        if (range == TargetRange.NONE && pulse <= 0.02f) return;
        int cx = c.getScaledWindowWidth() / 2, cy = c.getScaledWindowHeight() / 2;
        drawReachSignals(c, cx, cy, range, pulse);
    }

    private static void drawReachSignals(DrawContext c, int cx, int cy, TargetRange range, float pulse) {
        if (range != TargetRange.NONE) {
            boolean inRange = range == TargetRange.IN_RANGE;
            int r = inRange ? 7 : 10;
            int bCol = inRange ? 0xE634D399 : 0xCCFBBF24;
            int arm = inRange ? 3 : 2;
            for (int sx = -1; sx <= 1; sx += 2) {
                for (int sy = -1; sy <= 1; sy += 2) {
                    int x = cx + sx * r;
                    int y = cy + sy * r;
                    int hx1 = Math.min(x, x - sx * arm), hx2 = Math.max(x, x - sx * arm) + 1;
                    int vy1 = Math.min(y, y - sy * arm), vy2 = Math.max(y, y - sy * arm) + 1;
                    c.fill(hx1, y, hx2, y + 1, bCol);
                    c.fill(x, vy1, x + 1, vy2, bCol);
                }
            }
        }
        if (pulse > 0.04f) {
            int hmCol = Hud.withAlpha(Hud.lerpColor(0xFFFB7185, 0xFFFFFFFF, pulse * 0.7f), Math.round(pulse * 245));
            int start = 3 + Math.round((1f - pulse) * 2f);
            int len = 3;
            for (int i = 0; i < len; i++) {
                int o = start + i;
                c.fill(cx - o, cy - o, cx - o + 1, cy - o + 1, hmCol);
                c.fill(cx + o, cy - o, cx + o + 1, cy - o + 1, hmCol);
                c.fill(cx - o, cy + o, cx - o + 1, cy + o + 1, hmCol);
                c.fill(cx + o, cy + o, cx + o + 1, cy + o + 1, hmCol);
            }
        }
    }

    private static void arms(DrawContext c, int cx, int cy, int gap, int len, int col, int out) {
        // outline first so the colour stays readable on any background
        c.fill(cx - gap - len - 1, cy - 1, cx - gap + 1, cy + 2, out);
        c.fill(cx + gap, cy - 1, cx + gap + len + 1, cy + 2, out);
        c.fill(cx - 1, cy - gap - len - 1, cx + 2, cy - gap + 1, out);
        c.fill(cx - 1, cy + gap, cx + 2, cy + gap + len + 1, out);
        c.fill(cx - gap - len, cy, cx - gap, cy + 1, col);
        c.fill(cx + gap, cy, cx + gap + len, cy + 1, col);
        c.fill(cx, cy - gap - len, cx + 1, cy - gap, col);
        c.fill(cx, cy + gap, cx + 1, cy + gap + len, col);
    }

    private static void dot(DrawContext c, int cx, int cy, int r, int col, int out) {
        c.fill(cx - r - 1, cy - r - 1, cx + r + 2, cy + r + 2, out);
        c.fill(cx - r, cy - r, cx + r + 1, cy + r + 1, col);
    }
}
