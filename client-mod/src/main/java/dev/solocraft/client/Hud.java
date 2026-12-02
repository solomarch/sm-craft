package dev.solocraft.client;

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
                try {
                    size = m.draw(c, needScale ? Math.round(x / s) : x, needScale ? Math.round(y / s) : y, editing);
                } catch (Throwable t) {
                    markBroken(m, t);
                    continue;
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

    /** A box of text lines. Returns {width, height}. */
    public static int[] textBox(DrawContext c, int x, int y, List<String> lines) {
        TextRenderer t = tr();
        Config cfg = Config.get();
        int w = 0;
        for (String l : lines) w = Math.max(w, t.getWidth(l));
        boolean glass = cfg.background && cfg.glassHud;
        boolean accentBar = glass && cfg.hudAccentBar;
        int padX = glass ? 6 : 3;
        int padY = glass ? 4 : 3;
        int barOff = accentBar ? 4 : 0;
        int lh = t.fontHeight + (glass ? 2 : 1);
        int bw = w + padX * 2 + barOff;
        int bh = lines.size() * lh + padY * 2 - (glass ? 2 : 1);
        if (glass) {
            glassPanel(c, x, y, bw, bh, 0x48090C12, 0x2AFFFFFF);
            c.fill(x + 2, y + 1, x + bw - 2, y + 2, 0x14FFFFFF);
            if (accentBar) {
                c.fill(x + 2, y + 3, x + 4, y + bh - 3, cfg.accentColor());
            }
        } else if (cfg.background) {
            c.fill(x, y, x + bw, y + bh, 0x44000000);
        }
        int tx = x + padX + barOff;
        for (int i = 0; i < lines.size(); i++) {
            Gfx.text(c, t, lines.get(i), tx, y + padY + i * lh, 0xFFF1F5F9, cfg.shadow);
        }
        return new int[]{bw, bh};
    }

    public static int[] oneLine(DrawContext c, int x, int y, String text) {
        return textBox(c, x, y, List.of(text));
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
        int barOff = (glass && cfg.hudAccentBar) ? 4 : 0;
        return cardPadX() + barOff;
    }

    /** Draws the shared Obsidian Glass or minimal dark box background and returns the left content inset. */
    public static int cardFrame(DrawContext c, int x, int y, int w, int h) {
        Config cfg = Config.get();
        boolean glass = cfg.background && cfg.glassHud;
        boolean accentBar = glass && cfg.hudAccentBar;
        if (glass) {
            glassPanel(c, x, y, w, h, 0x48090C12, 0x2AFFFFFF);
            c.fill(x + 2, y + 1, x + w - 2, y + 2, 0x14FFFFFF);
            if (accentBar) {
                c.fill(x + 2, y + 3, x + 4, y + h - 3, cfg.accentColor());
            }
        } else if (cfg.background) {
            c.fill(x, y, x + w, y + h, 0x44000000);
        }
        return cardInset();
    }

    /** Draws a compact 4x4 rounded indicator dot. */
    public static void dot(DrawContext c, int x, int y, int color) {
        c.fill(x + 1, y, x + 3, y + 4, color);
        c.fill(x, y + 1, x + 4, y + 3, color);
    }

    private static final Map<Integer, float[]> HEAD_HP = new HashMap<>();
    private static final List<LivingEntity> CACHED_LIVING = new ArrayList<>();
    private static final List<TntEntity> CACHED_TNTS = new ArrayList<>();
    private static final Set<Integer> ACTIVE_IDS_SCRATCH = new HashSet<>();
    private static final List<HeadBar> VISIBLE_BARS_SCRATCH = new ArrayList<>();
    private static TntEntity cachedNearestTnt;
    private static long headLastNs;

    private record HeadBar(LivingEntity entity, int sx, int sy, double depth) {}

    public record CamFrame(float tickDelta, Vec3d pos, Vector3f forward, Vector3f up, Vector3f right, double halfH, int sw, int sh) {
        int[] project(double wx, double wy, double wz) {
            double dx = wx - pos.x, dy = wy - pos.y, dz = wz - pos.z;
            double cz = dx * forward.x + dy * forward.y + dz * forward.z;
            if (cz <= 0.2) return null;
            double cx = dx * right.x + dy * right.y + dz * right.z;
            double cy = dx * up.x + dy * up.y + dz * up.z;
            double scale = (sh * 0.5) / (cz * halfH);
            int sx = (int) Math.round(sw * 0.5 + cx * scale);
            int sy = (int) Math.round(sh * 0.5 - cy * scale);
            if (sx < -40 || sx > sw + 40 || sy < -24 || sy > sh + 24) return null;
            return new int[]{sx, sy, (int) Math.round(cz * 100.0)};
        }
    }

    /** Refreshes entity scans and line-of-sight voxel raycasts once per game tick (20Hz instead of 800Hz). */
    public static void tickWorldTargets(MinecraftClient mc) {
        if (mc == null || mc.player == null || mc.world == null) {
            CACHED_LIVING.clear();
            CACHED_TNTS.clear();
            cachedNearestTnt = null;
            HEAD_HP.clear();
            return;
        }
        if (Features.targetHealthOn) {
            List<LivingEntity> found = mc.world.getEntitiesByClass(
                    LivingEntity.class,
                    mc.player.getBoundingBox().expand(30.0),
                    e -> e != mc.player
                            && e.isAlive()
                            && !(e instanceof ArmorStandEntity)
                            && !e.isInvisibleTo(mc.player)
                            && mc.player.squaredDistanceTo(e) <= 900.0
                            && mc.player.canSee(e)
            );
            CACHED_LIVING.clear();
            CACHED_LIVING.addAll(found);
        } else if (!CACHED_LIVING.isEmpty()) {
            CACHED_LIVING.clear();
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

    public static CamFrame captureCam(MinecraftClient mc) {
        if (mc.player == null || mc.world == null || mc.currentScreen != null || mc.options.hudHidden || mc.gameRenderer == null) return null;
        Camera cam = mc.gameRenderer.getCamera();
        if (cam == null || !cam.isReady()) return null;
        float tickDelta = Compat.tickDelta(mc, cam);
        Vec3d camPos = Gfx.cameraPos(cam);
        if (camPos == null) return null;
        org.joml.Quaternionf rot = cam.getRotation();
        Vector3f forward = new Vector3f(0f, 0f, -1f).rotate(rot).normalize();
        Vector3f up = new Vector3f(0f, 1f, 0f).rotate(rot).normalize();
        Vector3f right = new Vector3f(forward).cross(up).normalize();
        double fov = Math.max(10.0, Math.min(140.0, Gfx.currentFov(mc, cam, tickDelta)));
        double halfH = Math.tan(Math.toRadians(fov) * 0.5);
        return new CamFrame(tickDelta, camPos, forward, up, right, halfH, mc.getWindow().getScaledWidth(), mc.getWindow().getScaledHeight());
    }

    /** Renders overhead health-bar-only indicators using the 20Hz-cached entity set. */
    public static void drawOverheadHealthBars(DrawContext c, CamFrame frame) {
        if (!Features.targetHealthOn || frame == null || CACHED_LIVING.isEmpty()) return;

        long now = System.nanoTime();
        float dt = headLastNs == 0 ? 0.016f : Math.min(0.1f, (now - headLastNs) / 1_000_000_000f);
        headLastNs = now;

        VISIBLE_BARS_SCRATCH.clear();
        ACTIVE_IDS_SCRATCH.clear();
        for (LivingEntity e : CACHED_LIVING) {
            if (!e.isAlive()) continue;
            ACTIVE_IDS_SCRATCH.add(e.getId());
            Vec3d ep = e.getLerpedPos(frame.tickDelta());
            int[] p = frame.project(ep.x, ep.y + e.getHeight() + 0.42, ep.z);
            if (p != null) VISIBLE_BARS_SCRATCH.add(new HeadBar(e, p[0], p[1], p[2] / 100.0));
        }

        HEAD_HP.keySet().retainAll(ACTIVE_IDS_SCRATCH);
        if (VISIBLE_BARS_SCRATCH.isEmpty()) return;
        VISIBLE_BARS_SCRATCH.sort(Comparator.comparingDouble((HeadBar b) -> -b.depth()));

        Config cfg = Config.get();
        for (HeadBar b : VISIBLE_BARS_SCRATCH) {
            LivingEntity e = b.entity();
            float hp = Math.max(0f, e.getHealth());
            float maxHp = Math.max(1f, e.getMaxHealth());
            float absorb = Math.max(0f, e.getAbsorptionAmount());

            float[] state = HEAD_HP.computeIfAbsent(e.getId(), k -> new float[]{hp, hp});
            state[0] += (hp - state[0]) * Math.min(1f, dt * 16f);
            if (state[1] < state[0]) state[1] = state[0];
            else state[1] += (state[0] - state[1]) * Math.min(1f, dt * 3.5f);

            int barW = Math.max(20, Math.min(44, (int) Math.round(135.0 / Math.max(2.6, b.depth()))));
            int barH = 5;
            int bx = b.sx() - barW / 2;
            int by = b.sy() - barH;

            glassPanel(c, bx, by, barW, barH, 0xD8090C12, 0x44FFFFFF);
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
            int[] p = frame.project(ep.x, ep.y + tnt.getHeight() + 0.45, ep.z);
            if (p == null) continue;
            int ticks = Math.max(0, tnt.getFuse());
            double sec = ticks / 20.0;
            float ratio = Math.max(0f, Math.min(1f, ticks / 80f));
            int col = sec < 1.0 ? 0xFFFB7185 : sec < 2.0 ? 0xFFFBBF24 : 0xFF34D399;
            String txt = String.format(java.util.Locale.ROOT, "%.1fs", sec);
            int w = Math.max(28, tr.getWidth(txt) + 8);
            int h = tr.fontHeight + 7;
            int bx = p[0] - w / 2;
            int by = p[1] - h;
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
        if (mc.player == null) return;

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
        glassPanel(c, bx, by, w, h, 0x8C090C12, withAlpha(col, 0xCC));
        dot(c, bx + 4, by + (h - 4) / 2, col);
        Gfx.text(c, tr, label, bx + 10, by + 3, 0xFFF1F5F9, cfg.shadow);
    }

    /** Rectangle with slightly cut corners. */
    public static void round(DrawContext c, int x, int y, int w, int h, int color) {
        if (w <= 2 || h <= 2) {
            if (w > 0 && h > 0) c.fill(x, y, x + w, y + h, color);
            return;
        }
        c.fill(x + 1, y, x + w - 1, y + h, color);
        c.fill(x, y + 1, x + w, y + h - 1, color);
    }

    /** 1px hairline border matching round() corners. */
    public static void roundBorder(DrawContext c, int x, int y, int w, int h, int color) {
        if (w <= 2 || h <= 2) return;
        c.fill(x + 1, y, x + w - 1, y + 1, color);
        c.fill(x + 1, y + h - 1, x + w - 1, y + h, color);
        c.fill(x, y + 1, x + 1, y + h - 1, color);
        c.fill(x + w - 1, y + 1, x + w, y + h - 1, color);
    }

    /** Obsidian Glass panel with rounded corners and hairline border. */
    public static void glassPanel(DrawContext c, int x, int y, int w, int h, int bg, int border) {
        round(c, x, y, w, h, bg);
        roundBorder(c, x, y, w, h, border);
    }
}
