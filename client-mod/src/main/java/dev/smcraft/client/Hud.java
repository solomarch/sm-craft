package dev.smcraft.client;

import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.render.Camera;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.TntEntity;
import net.minecraft.entity.decoration.ArmorStandEntity;
import net.minecraft.util.math.Vec3d;
import org.joml.Vector3f;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Shared drawing helpers and the HUD pass. */
public final class Hud {
    private Hud() {}

    /** Modules that threw an error on this Minecraft version are switched off for the session. */
    private static final Set<Module> BROKEN = new HashSet<>();
    private static String activeWidgetId;

    public static boolean isBroken(Module m) {
        return BROKEN.contains(m);
    }

    public static void markBroken(Module m, Throwable t) {
        if (BROKEN.add(m)) {
            SoloClient.LOG.error("Module '{}' does not work on this Minecraft version and was switched off: {}", m.name, t.toString());
            Chat.error("a feature does not fit this Minecraft version and was switched off: " + m.name);
        }
    }

    public static TextRenderer tr() {
        return MinecraftClient.getInstance().textRenderer;
    }

    /** Draws every enabled HUD module at its saved position. */
    public static void drawAll(DrawContext c, boolean editing) {
        FrameOptimizer.onFrameBegin();
        MinecraftClient mc = MinecraftClient.getInstance();
        int sw = mc.getWindow().getScaledWidth();
        int sh = mc.getWindow().getScaledHeight();
        float s = Gfx.canScale() ? Config.get().scale : 1f;
        boolean needScale = Math.abs(s - 1f) > 0.005f;
        // Modules the player has not moved are stacked automatically so nothing overlaps.
        int flowX = 4, flowY = 4, colW = 0;
        if (needScale) Gfx.pushScale(c, s);
        try {
            for (Module m : Modules.ALL) {
                if (!m.hasHud || !m.isEnabled() || isBroken(m)) continue;
                boolean placed = m.hasSavedPos();
                int x = placed ? Math.max(0, Math.min(m.x(), sw - 10)) : flowX;
                int y = placed ? Math.max(0, Math.min(m.y(), sh - 10)) : flowY;
                int[] size;
                activeWidgetId = m.id;
                try {
                    size = m.draw(c, needScale ? Math.round(x / s) : x, needScale ? Math.round(y / s) : y, editing);
                } catch (Throwable t) {
                    markBroken(m, t);
                    continue;
                } finally {
                    activeWidgetId = null;
                }
                m.lastX = x;
                m.lastY = y;
                m.lastW = Math.round(size[0] * s);
                m.lastH = Math.round(size[1] * s);
                if (!placed && m.lastH > 0) {
                    colW = Math.max(colW, m.lastW);
                    flowY += m.lastH + 4;
                    if (flowY > sh - 40) {
                        flowX += colW + 8;
                        flowY = 4;
                        colW = 0;
                    }
                }
            }
        } finally {
            if (needScale) Gfx.pop(c);
        }
    }

    private static final int[] BOX_SIZE = new int[2];

    /** A box of text lines. Returns reusable {width, height}. */
    public static int[] textBox(DrawContext c, int x, int y, List<String> lines) {
        return textBoxInternal(c, x, y, lines, null);
    }

    public static int[] oneLine(DrawContext c, int x, int y, String text) {
        return textBoxInternal(c, x, y, null, text);
    }

    private static int[] textBoxInternal(DrawContext c, int x, int y, List<String> lines, String single) {
        TextRenderer t = tr();
        Config cfg = Config.get();
        int count = single != null ? 1 : lines.size();
        int w = single != null ? t.getWidth(single) : 0;
        if (single == null) {
            for (int i = 0; i < count; i++) w = Math.max(w, t.getWidth(lines.get(i)));
        }
        boolean glass = cfg.background && cfg.glassHud;
        boolean accentBar = glass && cfg.widgetAccent(activeWidgetId);
        int padX = glass ? 6 : 3;
        int padY = glass ? 4 : 3;
        int barOff = accentBar ? 4 : 0;
        int lh = t.fontHeight + (glass ? 2 : 1);
        int bw = w + padX * 2 + barOff;
        int bh = count * lh + padY * 2 - (glass ? 2 : 1);
        if (glass) {
            float op = cfg.widgetOpacity(activeWidgetId);
            int topCol = withAlpha(0x000D0D10, Math.round(0xCC * op));
            int botCol = withAlpha(0x00000000, Math.round(0xD8 * op));
            int edgeCol = withAlpha(0x0008080A, Math.round(0xCC * op));
            c.fillGradient(x + 1, y, x + bw - 1, y + bh, topCol, botCol);
            c.fill(x, y + 1, x + 1, y + bh - 1, edgeCol);
            c.fill(x + bw - 1, y + 1, x + bw, y + bh - 1, edgeCol);
            roundBorder(c, x, y, bw, bh, 0x22FFFFFF);
            if (accentBar) {
                c.fill(x + 2, y + 3, x + 4, y + bh - 3, cfg.accentColor());
            }
        } else if (cfg.background) {
            c.fill(x + 1, y, x + bw - 1, y + bh, withAlpha(0, Math.round(0x66 * cfg.widgetOpacity(activeWidgetId))));
        }
        int tx = x + padX + barOff;
        if (single != null) {
            Gfx.text(c, t, single, tx, y + padY, 0xFFF1F5F9, cfg.shadow);
        } else {
            for (int i = 0; i < count; i++) {
                Gfx.text(c, t, lines.get(i), tx, y + padY + i * lh, 0xFFF1F5F9, cfg.shadow);
            }
        }
        BOX_SIZE[0] = bw;
        BOX_SIZE[1] = bh;
        return BOX_SIZE;
    }

    /** Linearly blends two ARGB colors (t clamped to 0..1). */
    public static int lerpColor(int c1, int c2, float t) {
        if (t <= 0f) return c1;
        if (t >= 1f) return c2;
        int a1 = (c1 >>> 24) & 0xFF, r1 = (c1 >>> 16) & 0xFF, g1 = (c1 >>> 8) & 0xFF, b1 = c1 & 0xFF;
        int a2 = (c2 >>> 24) & 0xFF, r2 = (c2 >>> 16) & 0xFF, g2 = (c2 >>> 8) & 0xFF, b2 = c2 & 0xFF;
        int a = Math.round(a1 + (a2 - a1) * t);
        int r = Math.round(r1 + (r2 - r1) * t);
        int g = Math.round(g1 + (g2 - g1) * t);
        int b = Math.round(b1 + (b2 - b1) * t);
        return (a << 24) | (r << 16) | (g << 8) | b;
    }

    public static int withAlpha(int argb, int alpha) {
        return ((Math.max(0, Math.min(255, alpha))) << 24) | (argb & 0x00FFFFFF);
    }

    /** Semantic performance/health color: green -> amber -> rose. */
    public static int tierColor(double goodRatio) {
        if (goodRatio >= 0.70) return 0xFF34D399;
        if (goodRatio >= 0.40) return 0xFFFBBF24;
        return 0xFFFB7185;
    }

    /** Horizontal outer content padding inside HUD cards. */
    public static int cardPadX() {
        Config cfg = Config.get();
        return (cfg.background && cfg.glassHud) ? 6 : 3;
    }

    /** Left content inset inside HUD cards (padding + optional accent bar). */
    public static int cardInset() {
        Config cfg = Config.get();
        boolean glass = cfg.background && cfg.glassHud;
        int barOff = (glass && cfg.widgetAccent(activeWidgetId)) ? 4 : 0;
        return cardPadX() + barOff;
    }

    /** Draws the shared Obsidian Glass or minimal dark box background and returns the left content inset. */
    public static int cardFrame(DrawContext c, int x, int y, int w, int h) {
        Config cfg = Config.get();
        boolean glass = cfg.background && cfg.glassHud;
        boolean accentBar = glass && cfg.widgetAccent(activeWidgetId);
        float op = cfg.widgetOpacity(activeWidgetId);
        if (glass) {
            int topCol = withAlpha(0x000D0D10, Math.round(0xCC * op));
            int botCol = withAlpha(0x00000000, Math.round(0xD8 * op));
            int edgeCol = withAlpha(0x0008080A, Math.round(0xCC * op));
            c.fillGradient(x + 1, y, x + bwClamp(w) - 1, y + h, topCol, botCol);
            c.fill(x, y + 1, x + 1, y + h - 1, edgeCol);
            c.fill(x + w - 1, y + 1, x + w, y + h - 1, edgeCol);
            roundBorder(c, x, y, w, h, 0x22FFFFFF);
            if (accentBar) {
                c.fill(x + 2, y + 3, x + 4, y + h - 3, cfg.accentColor());
            }
        } else if (cfg.background) {
            c.fill(x + 1, y, x + w - 1, y + h, withAlpha(0, Math.round(0x66 * op)));
        }
        return cardInset();
    }

    private static int bwClamp(int w) {
        return Math.max(2, w);
    }

    /** Draws a compact 3x3 pixel indicator dot with a single quad fill. */
    public static void dot(DrawContext c, int x, int y, int color) {
        c.fill(x, y, x + 3, y + 3, color);
    }

    private static final Map<Integer, float[]> HEAD_HP = new HashMap<>();
    private static final Map<Integer, Long> LOS_SEEN_UNTIL = new HashMap<>();
    private static final List<LivingEntity> CACHED_LIVING = new ArrayList<>();
    private static final List<TntEntity> CACHED_TNTS = new ArrayList<>();
    private static final Set<Integer> ACTIVE_IDS_SCRATCH = new HashSet<>();
    private static final List<HeadBar> VISIBLE_BARS_SCRATCH = new ArrayList<>();
    private static final int[] PROJ_SCRATCH = new int[3];
    private static final Vector3f FWD_SCRATCH = new Vector3f();
    private static final Vector3f UP_SCRATCH = new Vector3f();
    private static final Vector3f RIGHT_SCRATCH = new Vector3f();
    private static final CamFrame CAM_SCRATCH = new CamFrame();
    private static TntEntity cachedNearestTnt;
    private static long headLastNs;
    private static int worldTickSeq;
    private static double lastFovDeg = -1.0, lastHalfH;

    private static final class HeadBar {
        LivingEntity entity;
        int sx, sy;
        double depth;
    }

    public static final class CamFrame {
        float tickDelta;
        Vec3d pos;
        Vector3f forward, up, right;
        double halfH;
        int sw, sh;

        public float tickDelta() { return tickDelta; }
        public Vec3d pos() { return pos; }
        public Vector3f forward() { return forward; }
        public Vector3f up() { return up; }
        public Vector3f right() { return right; }
        public double halfH() { return halfH; }
        public int sw() { return sw; }
        public int sh() { return sh; }

        boolean projectInto(double wx, double wy, double wz, int[] out) {
            double dx = wx - pos.x, dy = wy - pos.y, dz = wz - pos.z;
            double cz = dx * forward.x + dy * forward.y + dz * forward.z;
            if (cz <= 0.2) return false;
            double cx = dx * right.x + dy * right.y + dz * right.z;
            double cy = dx * up.x + dy * up.y + dz * up.z;
            double scale = (sh * 0.5) / (cz * halfH);
            int sx = (int) Math.round(sw * 0.5 + cx * scale);
            int sy = (int) Math.round(sh * 0.5 - cy * scale);
            if (sx < -40 || sx > sw + 40 || sy < -24 || sy > sh + 24) return false;
            out[0] = sx;
            out[1] = sy;
            out[2] = (int) Math.round(cz * 100.0);
            return true;
        }
    }

    /** Refreshes entity scans and line-of-sight voxel raycasts at 10Hz (capped & cached for high FPS). */
    public static void tickWorldTargets(MinecraftClient mc) {
        if (mc == null || mc.player == null || mc.world == null) {
            CACHED_LIVING.clear();
            CACHED_TNTS.clear();
            LOS_SEEN_UNTIL.clear();
            cachedNearestTnt = null;
            HEAD_HP.clear();
            return;
        }
        worldTickSeq++;
        if ((worldTickSeq & 1) != 0) return;
        if (Features.targetHealthOn) {
            long now = System.currentTimeMillis();
            List<LivingEntity> nearby = mc.world.getEntitiesByClass(
                    LivingEntity.class,
                    mc.player.getBoundingBox().expand(20.0),
                    e -> e != mc.player
                            && e.isAlive()
                            && !(e instanceof ArmorStandEntity)
                            && !e.isInvisibleTo(mc.player)
                            && mc.player.squaredDistanceTo(e) <= 400.0
            );
            if (nearby.size() > 6) {
                nearby.sort(Comparator.comparingDouble(e -> mc.player.squaredDistanceTo(e)));
            }
            CACHED_LIVING.clear();
            ACTIVE_IDS_SCRATCH.clear();
            int rayChecks = 0;
            for (int i = 0; i < nearby.size() && CACHED_LIVING.size() < 6; i++) {
                LivingEntity e = nearby.get(i);
                Long cachedUntil = LOS_SEEN_UNTIL.get(e.getId());
                if (cachedUntil != null && cachedUntil > now) {
                    CACHED_LIVING.add(e);
                    ACTIVE_IDS_SCRATCH.add(e.getId());
                } else if (rayChecks < 2) {
                    rayChecks++;
                    if (mc.player.canSee(e)) {
                        LOS_SEEN_UNTIL.put(e.getId(), now + 350L);
                        CACHED_LIVING.add(e);
                        ACTIVE_IDS_SCRATCH.add(e.getId());
                    } else {
                        LOS_SEEN_UNTIL.remove(e.getId());
                    }
                }
            }
            if ((worldTickSeq % 20) == 0) {
                if (!HEAD_HP.isEmpty()) HEAD_HP.keySet().retainAll(ACTIVE_IDS_SCRATCH);
                if (LOS_SEEN_UNTIL.size() > 48) LOS_SEEN_UNTIL.entrySet().removeIf(en -> en.getValue() < now);
            }
        } else if (!CACHED_LIVING.isEmpty()) {
            CACHED_LIVING.clear();
            LOS_SEEN_UNTIL.clear();
            HEAD_HP.clear();
        }

        if (Features.tntTimerOn) {
            List<TntEntity> tnts = mc.world.getEntitiesByClass(
                    TntEntity.class,
                    mc.player.getBoundingBox().expand(24.0),
                    e -> e.isAlive() && mc.player.squaredDistanceTo(e) <= 576.0 && mc.player.canSee(e)
            );
            CACHED_TNTS.clear();
            CACHED_TNTS.addAll(tnts);
            TntEntity nearest = null;
            double bestSq = Double.MAX_VALUE;
            for (TntEntity t : tnts) {
                double sq = mc.player.squaredDistanceTo(t);
                if (sq < bestSq) {
                    bestSq = sq;
                    nearest = t;
                }
            }
            cachedNearestTnt = nearest;
        } else {
            CACHED_TNTS.clear();
            cachedNearestTnt = null;
        }
    }

    public static TntEntity nearestTnt() {
        return cachedNearestTnt;
    }

    public static boolean hasPendingWorldVisuals() {
        return !CACHED_LIVING.isEmpty()
                || !CACHED_TNTS.isEmpty()
                || (Features.waypointOn && Config.get().waypointWorldMarker && Config.get().waypointMatchesWorld(MinecraftClient.getInstance()));
    }

    public static CamFrame captureCam(MinecraftClient mc) {
        if (mc.player == null || mc.world == null || mc.currentScreen != null || mc.options.hudHidden || mc.gameRenderer == null) return null;
        Camera cam = mc.gameRenderer.getCamera();
        if (cam == null || !cam.isReady()) return null;
        float tickDelta = Compat.tickDelta(mc, cam);
        Vec3d camPos = Gfx.cameraPos(cam);
        if (camPos == null) return null;
        org.joml.Quaternionf rot = cam.getRotation();
        FWD_SCRATCH.set(0f, 0f, -1f).rotate(rot).normalize();
        UP_SCRATCH.set(0f, 1f, 0f).rotate(rot).normalize();
        RIGHT_SCRATCH.set(FWD_SCRATCH).cross(UP_SCRATCH).normalize();
        double fov = Math.max(10.0, Math.min(140.0, Gfx.currentFov(mc, cam, tickDelta)));
        if (Math.abs(fov - lastFovDeg) > 0.01) {
            lastFovDeg = fov;
            lastHalfH = Math.tan(Math.toRadians(fov) * 0.5);
        }
        double halfH = lastHalfH;
        CAM_SCRATCH.tickDelta = tickDelta;
        CAM_SCRATCH.pos = camPos;
        CAM_SCRATCH.forward = FWD_SCRATCH;
        CAM_SCRATCH.up = UP_SCRATCH;
        CAM_SCRATCH.right = RIGHT_SCRATCH;
        CAM_SCRATCH.halfH = halfH;
        CAM_SCRATCH.sw = mc.getWindow().getScaledWidth();
        CAM_SCRATCH.sh = mc.getWindow().getScaledHeight();
        return CAM_SCRATCH;
    }

    private static final List<HeadBar> HEAD_BAR_POOL = new ArrayList<>();

    /** Renders overhead health-bar-only indicators using the 20Hz-cached entity set with zero per-frame allocations. */
    public static void drawOverheadHealthBars(DrawContext c, CamFrame frame) {
        if (!Features.targetHealthOn || frame == null || CACHED_LIVING.isEmpty()) return;

        long now = System.nanoTime();
        float dt = headLastNs == 0 ? 0.016f : Math.min(0.1f, (now - headLastNs) / 1_000_000_000f);
        headLastNs = now;

        VISIBLE_BARS_SCRATCH.clear();
        int poolIdx = 0;
        for (int i = 0; i < CACHED_LIVING.size(); i++) {
            LivingEntity e = CACHED_LIVING.get(i);
            if (!e.isAlive()) continue;
            Vec3d ep = e.getLerpedPos(frame.tickDelta());
            if (frame.projectInto(ep.x, ep.y + e.getHeight() + 0.42, ep.z, PROJ_SCRATCH)) {
                HeadBar hb;
                if (poolIdx < HEAD_BAR_POOL.size()) {
                    hb = HEAD_BAR_POOL.get(poolIdx);
                } else {
                    hb = new HeadBar();
                    HEAD_BAR_POOL.add(hb);
                }
                poolIdx++;
                hb.entity = e;
                hb.sx = PROJ_SCRATCH[0];
                hb.sy = PROJ_SCRATCH[1];
                hb.depth = PROJ_SCRATCH[2] / 100.0;
                VISIBLE_BARS_SCRATCH.add(hb);
            }
        }

        if (VISIBLE_BARS_SCRATCH.isEmpty()) return;
        if (VISIBLE_BARS_SCRATCH.size() > 1) {
            VISIBLE_BARS_SCRATCH.sort((a, b) -> Double.compare(b.depth, a.depth));
        }

        Config cfg = Config.get();
        for (int i = 0; i < VISIBLE_BARS_SCRATCH.size(); i++) {
            HeadBar b = VISIBLE_BARS_SCRATCH.get(i);
            LivingEntity e = b.entity;
            float hp = Math.max(0f, e.getHealth());
            float maxHp = Math.max(1f, e.getMaxHealth());
            float absorb = Math.max(0f, e.getAbsorptionAmount());

            int id = e.getId();
            float[] state = HEAD_HP.get(id);
            if (state == null) {
                state = new float[]{hp, hp};
                HEAD_HP.put(id, state);
            }
            state[0] += (hp - state[0]) * Math.min(1f, dt * 16f);
            if (state[1] < state[0]) state[1] = state[0];
            else state[1] += (state[0] - state[1]) * Math.min(1f, dt * 3.5f);

            int barW = Math.max(20, Math.min(44, (int) Math.round(135.0 / Math.max(2.6, b.depth))));
            int barH = 5;
            int bx = b.sx - barW / 2;
            int by = b.sy - barH;

            c.fill(bx, by, bx + barW, by + barH, 0xCC090C12);
            int innerW = Math.max(2, barW - 2);
            float hpRatio = Math.max(0f, Math.min(1f, state[0] / maxHp));
            float trailRatio = Math.max(hpRatio, Math.min(1f, state[1] / maxHp));

            int trailW = Math.round(innerW * trailRatio);
            if (trailW > 1) {
                c.fill(bx + 1, by + 1, bx + 1 + trailW, by + barH - 1, 0xFFFDE68A);
            }
            int fillCol = cfg.dynamicColors ? tierColor(hpRatio) : cfg.accentColor();
            int fillW = Math.max(hp > 0f ? 2 : 0, Math.round(innerW * hpRatio));
            if (fillW > 0) {
                c.fill(bx + 1, by + 1, bx + 1 + fillW, by + barH - 1, fillCol);
            }
            if (absorb > 0f) {
                int absW = Math.max(2, Math.min(innerW, Math.round(innerW * (absorb / maxHp))));
                c.fill(bx + 1, by + barH - 2, bx + 1 + absW, by + barH - 1, 0xFFFBBF24);
            }
        }
    }

    /** Renders floating color-coded countdown + fuse bars directly over primed TNT using 20Hz-cached TNT list. */
    public static void drawWorldTntTimers(DrawContext c, CamFrame frame) {
        if (!Features.tntTimerOn || frame == null || CACHED_TNTS.isEmpty()) return;

        TextRenderer tr = tr();
        Config cfg = Config.get();
        for (TntEntity tnt : CACHED_TNTS) {
            if (!tnt.isAlive()) continue;
            Vec3d ep = tnt.getLerpedPos(frame.tickDelta());
            if (!frame.projectInto(ep.x, ep.y + tnt.getHeight() + 0.45, ep.z, PROJ_SCRATCH)) continue;
            int ticks = Math.max(0, tnt.getFuse());
            double sec = ticks / 20.0;
            float ratio = Math.max(0f, Math.min(1f, ticks / 80f));
            int col = sec < 1.0 ? 0xFFFB7185 : sec < 2.0 ? 0xFFFBBF24 : 0xFF34D399;
            String txt = String.format(java.util.Locale.ROOT, "%.1fs", sec);
            int w = Math.max(28, tr.getWidth(txt) + 8);
            int h = tr.fontHeight + 7;
            int bx = PROJ_SCRATCH[0] - w / 2;
            int by = PROJ_SCRATCH[1] - h;
            glassPanel(c, bx, by, w, h, 0xAA090C12, withAlpha(col, 0xAA));
            Gfx.text(c, tr, txt, bx + (w - tr.getWidth(txt)) / 2, by + 2, col, cfg.shadow);
            int barW = w - 6;
            c.fill(bx + 3, by + h - 3, bx + 3 + barW, by + h - 2, 0x26FFFFFF);
            c.fill(bx + 3, by + h - 3, bx + 3 + Math.max(1, Math.round(barW * ratio)), by + h - 2, col);
        }
    }

    /** Renders a floating Xaero-style 3D waypoint marker pill pinned cleanly inside viewport bounds. */
    public static void drawWorldWaypoint(DrawContext c, CamFrame frame) {
        if (!Features.waypointOn || frame == null) return;
        Config cfg = Config.get();
        int[] wp = cfg.waypoint;
        if (!cfg.waypointWorldMarker || wp == null) return;
        MinecraftClient mc = MinecraftClient.getInstance();
        if (mc.player == null || !cfg.waypointMatchesWorld(mc)) return;

        double wx = wp[0] + 0.5, wy = wp[1] + 1.6, wz = wp[2] + 0.5;
        double dist = Math.sqrt(mc.player.squaredDistanceTo(wx, wp[1] + 0.5, wz));
        if (dist < 2.5) return;

        double dx = wx - frame.pos().x, dy = wy - frame.pos().y, dz = wz - frame.pos().z;
        double cz = dx * frame.forward().x + dy * frame.forward().y + dz * frame.forward().z;
        double cx = dx * frame.right().x + dy * frame.right().y + dz * frame.right().z;
        double cy = dx * frame.up().x + dy * frame.up().y + dz * frame.up().z;

        int sx, sy;
        boolean clamped = false;
        if (cz > 0.25) {
            double scale = (frame.sh() * 0.5) / (cz * frame.halfH());
            sx = (int) Math.round(frame.sw() * 0.5 + cx * scale);
            sy = (int) Math.round(frame.sh() * 0.5 - cy * scale);
        } else {
            double len = Math.max(0.001, Math.hypot(cx, cy));
            sx = (int) Math.round(frame.sw() * 0.5 + (cx / len) * frame.sw());
            sy = (int) Math.round(frame.sh() * 0.5 + (cy / len) * frame.sh());
            clamped = true;
        }

        String dStr = dist >= 1000.0
                ? String.format(java.util.Locale.ROOT, "%.1fkm", dist / 1000.0)
                : Math.round(dist) + "m";
        String label = "WP " + dStr;
        TextRenderer tr = tr();
        int w = tr.getWidth(label) + 12;
        int h = tr.fontHeight + 6;
        int pad = 8;
        int bx = Math.max(pad, Math.min(frame.sw() - w - pad, sx - w / 2));
        int by = Math.max(pad, Math.min(frame.sh() - h - pad, sy - h / 2));
        if (bx == pad || bx == frame.sw() - w - pad || by == pad || by == frame.sh() - h - pad) clamped = true;

        int col = clamped ? 0xFFFBBF24 : cfg.accentColor();
        glassPanel(c, bx, by, w, h, 0xB8050506, withAlpha(col, 0xCC));
        dot(c, bx + 4, by + (h - 4) / 2, col);
        Gfx.text(c, tr, label, bx + 10, by + 3, 0xFFF1F5F9, cfg.shadow);
    }

    /** Retro pixel panel (crisp square bevel corners). */
    public static void round(DrawContext c, int x, int y, int w, int h, int color) {
        if (w > 0 && h > 0) c.fill(x, y, x + w, y + h, color);
    }

    /** 1px pixel border. */
    public static void roundBorder(DrawContext c, int x, int y, int w, int h, int color) {
        if (w <= 4 || h <= 4) return;
        // Crisp 2px rounded-corner outline (non-blocky)
        c.fill(x + 2, y, x + w - 2, y + 1, color);
        c.fill(x + 2, y + h - 1, x + w - 2, y + h, color);
        c.fill(x, y + 2, x + 1, y + h - 2, color);
        c.fill(x + w - 1, y + 2, x + w, y + h - 2, color);
        c.fill(x + 1, y + 1, x + 2, y + 2, color);
        c.fill(x + w - 2, y + 1, x + w - 1, y + 2, color);
        c.fill(x + 1, y + h - 2, x + 2, y + h - 1, color);
        c.fill(x + w - 2, y + h - 2, x + w - 1, y + h - 1, color);
    }

    /** Pure OLED glassmorphism panel: rounded corners, deep OLED fill, and opposite-corner rim glow. */
    public static void glassPanel(DrawContext c, int x, int y, int w, int h, int bg, int border) {
        if (w <= 0 || h <= 0) return;
        Config cfg = Config.get();
        int glow = cfg.glassGlowColor();
        int bgA = (bg >>> 24) & 0xFF;
        int br = (bg >>> 16) & 0xFF, bb = bg & 0xFF, bgg = (bg >>> 8) & 0xFF;
        int topLit = (Math.min(255, Math.max(0, bgA - 8)) << 24)
                | (Math.min(255, br + 10) << 16)
                | (Math.min(255, bgg + 10) << 8)
                | Math.min(255, bb + 12);
        int botDark = (bgA << 24)
                | (Math.max(0, br - 4) << 16)
                | (Math.max(0, bgg - 4) << 8)
                | Math.max(0, bb - 4);
        if (w > 6 && h > 6) {
            c.fillGradient(x + 2, y, x + w - 2, y + 1, topLit, topLit);
            c.fillGradient(x + 1, y + 1, x + w - 1, y + 2, topLit, topLit);
            c.fillGradient(x, y + 2, x + w, y + h - 2, topLit, botDark);
            c.fillGradient(x + 1, y + h - 2, x + w - 1, y + h - 1, botDark, botDark);
            c.fillGradient(x + 2, y + h - 1, x + w - 2, y + h, botDark, botDark);
        } else {
            c.fillGradient(x, y, x + w, y + h, topLit, botDark);
        }
        roundBorder(c, x, y, w, h, border);
        // Signature dual-corner faded rim glow (top-right + bottom-left) matching the desktop launcher
        if (w >= 14 && h >= 10) {
            int segW = Math.max(4, Math.min(w / 3, 72));
            int segH = Math.max(3, Math.min(h / 3, 56));
            int peak = 0xB0;
            for (int i = 2; i < segW; i++) {
                float t = 1f - (float) i / segW;
                int a = Math.round(peak * t * t);
                if (a > 4) c.fill(x + w - 1 - i, y, x + w - i, y + 1, withAlpha(glow, a));
            }
            for (int i = 2; i < segH; i++) {
                float t = 1f - (float) i / segH;
                int a = Math.round(peak * t * t);
                if (a > 4) c.fill(x + w - 1, y + i, x + w, y + i + 1, withAlpha(glow, a));
            }
            for (int i = 2; i < segW; i++) {
                float t = 1f - (float) i / segW;
                int a = Math.round(peak * t * t);
                if (a > 4) c.fill(x + i, y + h - 1, x + i + 1, y + h, withAlpha(glow, a));
            }
            for (int i = 2; i < segH; i++) {
                float t = 1f - (float) i / segH;
                int a = Math.round(peak * t * t);
                if (a > 4) c.fill(x, y + h - 1 - i, x + 1, y + h - i, withAlpha(glow, a));
            }
        }
    }
}
