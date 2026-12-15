package dev.solocraft.client;

import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.client.network.ServerInfo;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.TntEntity;
import net.minecraft.util.hit.EntityHitResult;
import net.minecraft.entity.EquipmentSlot;
import net.minecraft.entity.effect.StatusEffectInstance;
import net.minecraft.item.ItemStack;
import net.minecraft.util.math.Direction;

import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.List;

/** Every module of the client. */
public final class Modules {
    public static final List<Module> ALL = new ArrayList<>();

    private Modules() {}

    private static MinecraftClient mc() {
        return MinecraftClient.getInstance();
    }

    /** A module that is just a few lines of text. */
    private abstract static class TextModule extends Module {
        TextModule(String id, String name, String desc, int x, int y, boolean on) {
            this(id, name, desc, "HUD", x, y, on);
        }

        TextModule(String id, String name, String desc, String category, int x, int y, boolean on) {
            super(id, name, desc, category, on, true, x, y);
        }

        abstract List<String> lines(MinecraftClient mc);

        @Override
        public int[] draw(DrawContext c, int x, int y, boolean editing) {
            MinecraftClient mc = mc();
            if (mc.player == null) return size(0, 0);
            List<String> l = lines(mc);
            if (l == null || l.isEmpty()) {
                if (!editing) return size(0, 0);
                l = List.of(name);
            }
            return Hud.textBox(c, x, y, l);
        }
    }

    public static void init() {
        if (!ALL.isEmpty()) return;

        ALL.add(new Module("fps", "FPS", "Live in-game FPS counter with dynamic color coding.", "HUD", true, true, 4, 4) {
            private int lastFps = -1;
            private String cachedNum = "0";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                Config cfg = Config.get();
                var tr = Hud.tr();
                int fps = mc.getCurrentFps();
                if (fps != lastFps) {
                    lastFps = fps;
                    cachedNum = Integer.toString(fps);
                }
                int fpsCol = cfg.dynamicColors
                        ? Hud.tierColor(fps >= 60 ? 1.0 : fps >= 30 ? 0.5 : 0.1)
                        : 0xFFF1F5F9;
                String unit = " FPS";
                int textW = 8 + tr.getWidth(cachedNum) + tr.getWidth(unit);
                int h = tr.fontHeight + 7;
                int totalW = Hud.cardInset() + textW + Hud.cardPadX();
                int inset = Hud.cardFrame(c, x, y, totalW, h);
                int cy = y + 4;
                Hud.dot(c, x + inset, cy + 2, fpsCol);
                Gfx.text(c, tr, cachedNum, x + inset + 8, cy, fpsCol, cfg.shadow);
                Gfx.text(c, tr, unit, x + inset + 8 + tr.getWidth(cachedNum), cy, 0xFF94A3B8, cfg.shadow);
                return size(totalW, h);
            }
        });

        ALL.add(new Module("coords", "Coordinates", "Color-coded XYZ, facing cardinal badge, and Nether/Overworld portal conversion.", "HUD", false, true, 4, 26) {
            private int lastBx = Integer.MIN_VALUE, lastBy = Integer.MIN_VALUE, lastBz = Integer.MIN_VALUE;
            private Direction lastDir;
            private String lastDim = "";
            private boolean lastPortal;
            private String sx = "0", sy = "0", sz = "0", facing = "", portalLine;
            private int portalCol = 0xFF94A3B8, innerW;
            private int xLblW = -1, yLblW = -1, zLblW = -1, sxW, syW, szW, facingW;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                if (xLblW < 0) {
                    xLblW = tr.getWidth("X ");
                    yLblW = tr.getWidth("  Y ");
                    zLblW = tr.getWidth("  Z ");
                }

                int bx = mc.player.getBlockX(), by = mc.player.getBlockY(), bz = mc.player.getBlockZ();
                Direction dir = mc.player.getHorizontalFacing();
                String dim = mc.world != null ? mc.world.getRegistryKey().getValue().getPath() : "overworld";
                if (bx != lastBx || by != lastBy || bz != lastBz || dir != lastDir || !dim.equals(lastDim) || cfg.coordsPortal != lastPortal) {
                    lastBx = bx; lastBy = by; lastBz = bz;
                    lastDir = dir; lastDim = dim; lastPortal = cfg.coordsPortal;
                    facing = switch (dir) {
                        case NORTH -> "N -Z";
                        case SOUTH -> "S +Z";
                        case EAST -> "E +X";
                        case WEST -> "W -X";
                        default -> "";
                    };
                    portalLine = null;
                    portalCol = 0xFF94A3B8;
                    if (cfg.coordsPortal) {
                        if ("overworld".equals(dim)) {
                            portalLine = "NETHER  " + Math.floorDiv(bx, 8) + " / " + Math.floorDiv(bz, 8);
                            portalCol = 0xFFF59E0B;
                        } else if ("the_nether".equals(dim)) {
                            portalLine = "OVERWORLD  " + (bx * 8) + " / " + (bz * 8);
                            portalCol = 0xFF34D399;
                        }
                    }
                    sx = String.valueOf(bx);
                    sy = String.valueOf(by);
                    sz = String.valueOf(bz);
                    sxW = tr.getWidth(sx);
                    syW = tr.getWidth(sy);
                    szW = tr.getWidth(sz);
                    facingW = tr.getWidth(facing);
                    int r1W = xLblW + sxW + yLblW + syW + zLblW + szW + 10 + facingW;
                    innerW = portalLine != null ? Math.max(r1W, tr.getWidth(portalLine)) : r1W;
                }
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = portalLine != null ? tr.fontHeight * 2 + 9 : tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();
                int py = y + 4;

                int xCol = cfg.dynamicColors ? 0xFFFB7185 : 0xFF94A3B8;
                int yCol = cfg.dynamicColors ? 0xFF34D399 : 0xFF94A3B8;
                int zCol = cfg.dynamicColors ? 0xFF38BDF8 : 0xFF94A3B8;

                Gfx.text(c, tr, "X ", cx, py, xCol, cfg.shadow);
                cx += xLblW;
                Gfx.text(c, tr, sx, cx, py, 0xFFF1F5F9, cfg.shadow);
                cx += sxW;

                Gfx.text(c, tr, "  Y ", cx, py, yCol, cfg.shadow);
                cx += yLblW;
                Gfx.text(c, tr, sy, cx, py, 0xFFF1F5F9, cfg.shadow);
                cx += syW;

                Gfx.text(c, tr, "  Z ", cx, py, zCol, cfg.shadow);
                cx += zLblW;
                Gfx.text(c, tr, sz, cx, py, 0xFFF1F5F9, cfg.shadow);

                Gfx.text(c, tr, facing, rx - facingW, py, cfg.accentColor(), cfg.shadow);

                if (portalLine != null) {
                    Gfx.text(c, tr, portalLine, x + inset, y + 4 + tr.fontHeight + 2, portalCol, cfg.shadow);
                }
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("cps", "CPS", "Dual LMB/RMB click tracker with click flash, activity meters, and peak CPS.", "HUD", true, true, 4, 34) {
            private int lastL = -1, lastR = -1, lastPkL = -1, lastPkR = -1;
            private int lTagW = -1, rTagW = -1, lValW, rValW, pkW;
            private String lVal = "0", rVal = "0", pk = "PEAK 0 | 0";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                Config cfg = Config.get();
                var tr = Hud.tr();
                if (lTagW < 0) {
                    lTagW = tr.getWidth("LMB ");
                    rTagW = tr.getWidth(" RMB");
                }
                int l = Tracker.left(), r = Tracker.right();
                int pkL = Tracker.peakLeft(), pkR = Tracker.peakRight();
                if (l != lastL) { lastL = l; lVal = String.valueOf(l); lValW = tr.getWidth(lVal); }
                if (r != lastR) { lastR = r; rVal = String.valueOf(r); rValW = tr.getWidth(rVal); }
                if (pkL != lastPkL || pkR != lastPkR) { lastPkL = pkL; lastPkR = pkR; pk = "PEAK " + pkL + " | " + pkR; pkW = tr.getWidth(pk); }
                float lp = cfg.cpsPeak ? Tracker.leftPulse() : (Tracker.leftDown() ? 1f : 0f);
                float rp = cfg.cpsPeak ? Tracker.rightPulse() : (Tracker.rightDown() ? 1f : 0f);
                int accent = cfg.accentColor();

                int leftW = Math.max(38, lTagW + lValW + 8);
                int rightW = Math.max(38, rValW + rTagW + 8);
                int midGap = 7;

                boolean showPeak = cfg.cpsPeak;
                int h = showPeak ? tr.fontHeight * 2 + 8 : tr.fontHeight + 9;
                int totalW = Hud.cardInset() + leftW + midGap + rightW + Hud.cardPadX();
                int inset = Hud.cardFrame(c, x, y, totalW, h);

                int lx = x + inset;
                int rx = lx + leftW + midGap;
                int zoneH = tr.fontHeight + 4;

                // Pass 1: all fills & meters before text
                if (lp > 0.02f) {
                    Hud.round(c, lx, y + 3, leftW, zoneH, Hud.withAlpha(accent, Math.round(lp * 85)));
                }
                if (rp > 0.02f) {
                    Hud.round(c, rx, y + 3, rightW, zoneH, Hud.withAlpha(accent, Math.round(rp * 85)));
                }
                int divX = lx + leftW + midGap / 2;
                c.fill(divX, y + 4, divX + 1, y + 3 + zoneH - 1, 0x26FFFFFF);
                int barY = y + 3 + zoneH + 2;
                if (showPeak) {
                    c.fill(lx, barY, lx + leftW, barY + 1, 0x22FFFFFF);
                    c.fill(rx, barY, rx + rightW, barY + 1, 0x22FFFFFF);
                    int lFill = Math.min(leftW, Math.round((l / 18f) * leftW));
                    int rFill = Math.min(rightW, Math.round((r / 18f) * rightW));
                    if (lFill > 0) c.fill(lx, barY, lx + lFill, barY + 1, accent);
                    if (rFill > 0) c.fill(rx + rightW - rFill, barY, rx + rightW, barY + 1, accent);
                }

                // Pass 2: all text
                int lNumCol = cfg.dynamicColors && l >= 12 ? accent : (lp > 0.01f ? Hud.lerpColor(0xFFF1F5F9, 0xFFFFFFFF, lp) : 0xFFF1F5F9);
                int rNumCol = cfg.dynamicColors && r >= 12 ? accent : (rp > 0.01f ? Hud.lerpColor(0xFFF1F5F9, 0xFFFFFFFF, rp) : 0xFFF1F5F9);
                int lLblCol = lp > 0.01f ? Hud.lerpColor(0xFF94A3B8, 0xFFF1F5F9, lp) : 0xFF94A3B8;
                int rLblCol = rp > 0.01f ? Hud.lerpColor(0xFF94A3B8, 0xFFF1F5F9, rp) : 0xFF94A3B8;

                int lTextX = lx + (leftW - (lTagW + lValW)) / 2;
                Gfx.text(c, tr, "LMB ", lTextX, y + 5, lLblCol, cfg.shadow);
                Gfx.text(c, tr, lVal, lTextX + lTagW, y + 5, lNumCol, cfg.shadow);

                int rTextX = rx + (rightW - (rValW + rTagW)) / 2;
                Gfx.text(c, tr, rVal, rTextX, y + 5, rNumCol, cfg.shadow);
                Gfx.text(c, tr, " RMB", rTextX + rValW, y + 5, rLblCol, cfg.shadow);

                if (showPeak) {
                    Gfx.text(c, tr, pk, lx + (leftW + midGap + rightW - pkW) / 2, barY + 2, 0xFF64748B, cfg.shadow);
                }
                return size(totalW, h);
            }
        });

        ALL.add(new Module("combo", "Combo Counter", "Animated PvP hit streak with decay timer bar and session best.", "HUD", false, true, 260, 224) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                Config cfg = Config.get();
                var tr = Hud.tr();
                int n = Tracker.combo();
                boolean preview = false;
                if (n == 0) {
                    if (!editing) return size(0, 0);
                    preview = true;
                    n = 3;
                }
                int best = preview ? 7 : Math.max(n, Tracker.bestCombo());
                float remain = preview ? 0.68f : Tracker.comboRemaining();
                float pulse = preview ? 0f : Tracker.attackPulse();

                String num = n + "x";
                String tag = " COMBO";
                String bestStr = "BEST " + best;
                int numW = tr.getWidth(num);
                int bestW = tr.getWidth(bestStr);
                int innerW = Math.max(94, numW + tr.getWidth(tag) + 10 + bestW);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 12;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                int baseCol = cfg.dynamicColors
                        ? (n >= 8 ? cfg.accentColor() : n >= 4 ? 0xFFFBBF24 : 0xFF34D399)
                        : cfg.accentColor();
                int numCol = pulse > 0.01f ? Hud.lerpColor(baseCol, 0xFFFFFFFF, pulse) : baseCol;

                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 2, 0x22FFFFFF);
                c.fill(cx, barY, cx + Math.max(2, Math.round(innerW * remain)), barY + 2, baseCol);

                Gfx.text(c, tr, num, cx, y + 4, numCol, cfg.shadow);
                Gfx.text(c, tr, tag, cx + numW, y + 4, 0xFFCBD5E1, cfg.shadow);
                Gfx.text(c, tr, bestStr, rx - bestW, y + 4, 0xFF64748B, cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("keys", "Keystrokes", "Smooth animated WASD, bound key labels, two-line CPS buttons, and glowing spacebar.", "HUD", true, true, 4, 66) {
            private final float[] anim = new float[7];
            private final boolean[] pressed = new boolean[7];
            private final String[] cachedBoundKey = new String[4];
            private final String[] cachedKeyLbl = {"W", "A", "S", "D"};
            private final int[] cachedKeyW = {-1, -1, -1, -1};
            private final String[] fallbacks = {"W", "A", "S", "D"};
            private int lastLCps = -1, lastRCps = -1, lTagW = -1, rTagW = -1, lSubW, rSubW;
            private String lCpsSub = "0 CPS", rCpsSub = "0 CPS";
            private long lastNs;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                if (lTagW < 0) {
                    lTagW = tr.getWidth("LMB");
                    rTagW = tr.getWidth("RMB");
                }
                long now = System.nanoTime();
                float dt = lastNs == 0 ? 0.016f : Math.min(0.1f, (now - lastNs) / 1_000_000_000f);
                lastNs = now;

                pressed[0] = mc.options.forwardKey.isPressed();
                pressed[1] = mc.options.leftKey.isPressed();
                pressed[2] = mc.options.backKey.isPressed();
                pressed[3] = mc.options.rightKey.isPressed();
                pressed[4] = Tracker.leftDown();
                pressed[5] = Tracker.rightDown();
                pressed[6] = mc.options.jumpKey.isPressed();
                for (int i = 0; i < anim.length; i++) {
                    float target = pressed[i] ? 1f : 0f;
                    if (!cfg.smoothKeystrokes) {
                        anim[i] = target;
                    } else if (anim[i] != target) {
                        float speed = pressed[i] ? 22f : 11f;
                        float step = Math.min(1f, dt * speed);
                        anim[i] += (target - anim[i]) * step;
                        if (Math.abs(target - anim[i]) < 0.01f) anim[i] = target;
                    }
                }

                int s = 22, g = 2, totalW = 3 * s + 2 * g; // 70px
                int mh = 22, hw = (totalW - g) / 2;         // 34px
                int sh = 13;
                float lPulse = Math.max(anim[4], Tracker.leftPulse() * 0.75f);
                float rPulse = Math.max(anim[5], Tracker.rightPulse() * 0.75f);

                // Resolve cached bound key labels cleanly before batching draws
                keyLabel(0, mc.options.forwardKey);
                keyLabel(1, mc.options.leftKey);
                keyLabel(2, mc.options.backKey);
                keyLabel(3, mc.options.rightKey);
                int lc = Tracker.left(), rc = Tracker.right();
                if (lc != lastLCps || lSubW == 0) { lastLCps = lc; lCpsSub = lc + " CPS"; lSubW = tr.getWidth(lCpsSub); }
                if (rc != lastRCps || rSubW == 0) { lastRCps = rc; rCpsSub = rc + " CPS"; rSubW = tr.getWidth(rCpsSub); }

                // Pass 1: all key & bar fills (single DrawContext GUI pass before text)
                drawKeyFrame(c, x + s + g, y, s, s, anim[0]);
                drawKeyFrame(c, x, y + s + g, s, s, anim[1]);
                drawKeyFrame(c, x + s + g, y + s + g, s, s, anim[2]);
                drawKeyFrame(c, x + 2 * (s + g), y + s + g, s, s, anim[3]);
                drawKeyFrame(c, x, y + 2 * (s + g), hw, mh, lPulse);
                drawMousePulseBar(c, x, y + 2 * (s + g), hw, mh, lPulse);
                drawKeyFrame(c, x + hw + g, y + 2 * (s + g), hw, mh, rPulse);
                drawMousePulseBar(c, x + hw + g, y + 2 * (s + g), hw, mh, rPulse);
                int spY = y + 2 * (s + g) + mh + g;
                drawKeyFrame(c, x, spY, totalW, sh, anim[6]);
                int barW = 24 + Math.round(anim[6] * 18);
                int barX = x + (totalW - barW) / 2;
                int barY = spY + sh / 2 - 1;
                int barCol = anim[6] > 0.01f ? Hud.lerpColor(0xFF94A3B8, 0xFFFFFFFF, anim[6]) : 0xFF94A3B8;
                Hud.round(c, barX, barY, barW, 2, barCol);

                // Pass 2: all key & mouse text labels
                drawKeyText(c, x + s + g, y, s, s, 0, anim[0]);
                drawKeyText(c, x, y + s + g, s, s, 1, anim[1]);
                drawKeyText(c, x + s + g, y + s + g, s, s, 2, anim[2]);
                drawKeyText(c, x + 2 * (s + g), y + s + g, s, s, 3, anim[3]);
                drawMouseText(c, x, y + 2 * (s + g), hw, "LMB", lTagW, lCpsSub, lSubW, lPulse);
                drawMouseText(c, x + hw + g, y + 2 * (s + g), hw, "RMB", rTagW, rCpsSub, rSubW, rPulse);

                return size(totalW, 2 * (s + g) + mh + g + sh);
            }

            private String keyLabel(int idx, KeyBinding k) {
                try {
                    String tk = k.getBoundKeyTranslationKey();
                    if (!tk.equals(cachedBoundKey[idx]) || cachedKeyW[idx] < 0) {
                        cachedBoundKey[idx] = tk;
                        String s = k.getBoundKeyLocalizedText().getString().trim();
                        if (s.isEmpty()) cachedKeyLbl[idx] = fallbacks[idx];
                        else if (s.length() <= 3) cachedKeyLbl[idx] = s.toUpperCase(java.util.Locale.ROOT);
                        else cachedKeyLbl[idx] = s.substring(0, 2).toUpperCase(java.util.Locale.ROOT);
                        cachedKeyW[idx] = Hud.tr().getWidth(cachedKeyLbl[idx]);
                    }
                    return cachedKeyLbl[idx];
                } catch (Throwable t) {
                    if (cachedKeyW[idx] < 0) cachedKeyW[idx] = Hud.tr().getWidth(fallbacks[idx]);
                    return fallbacks[idx];
                }
            }

            private void drawKeyFrame(DrawContext c, int x, int y, int w, int h, float t) {
                Config cfg = Config.get();
                int idleBg = cfg.glassHud
                        ? (cfg.background ? 0x52080D1A : 0x18090C12)
                        : (cfg.background ? 0x44000000 : 0x18000000);
                if (t <= 0.01f) {
                    c.fill(x, y, x + w, y + h, idleBg);
                    if (cfg.glassHud) c.fill(x, y, x + w, y + 1, 0x1EFFFFFF);
                } else {
                    int fill = Hud.lerpColor(idleBg, cfg.accentWithAlpha(0xA8), t);
                    c.fill(x, y, x + w, y + h, fill);
                    if (cfg.glassHud) c.fill(x, y + h - 1, x + w, y + h, cfg.accentColor());
                }
            }

            private void drawMousePulseBar(DrawContext c, int x, int y, int w, int h, float t) {
                if (t > 0.05f) {
                    int lineW = Math.round((w - 6) * t);
                    int lx = x + (w - lineW) / 2;
                    c.fill(lx, y + h - 2, lx + lineW, y + h - 1, Hud.lerpColor(Config.get().accentColor(), 0xFFFFFFFF, t * 0.5f));
                }
            }

            private void drawKeyText(DrawContext c, int x, int y, int w, int h, int idx, float t) {
                var tr = Hud.tr();
                int textCol = t <= 0.01f ? 0xFFCBD5E1 : Hud.lerpColor(0xFFCBD5E1, 0xFFFFFFFF, t);
                Gfx.text(c, tr, cachedKeyLbl[idx], x + (w - cachedKeyW[idx]) / 2, y + (h - tr.fontHeight) / 2 + 1, textCol, Config.get().shadow);
            }

            private void drawMouseText(DrawContext c, int x, int y, int w, String label, int lblW, String sub, int subW, float t) {
                var tr = Hud.tr();
                int lblCol = t <= 0.01f ? 0xFFF1F5F9 : Hud.lerpColor(0xFFF1F5F9, 0xFFFFFFFF, t);
                int subCol = t <= 0.01f ? 0xFF94A3B8 : Hud.lerpColor(0xFF94A3B8, 0xFFF8FAFC, t);
                Gfx.text(c, tr, label, x + (w - lblW) / 2, y + 3, lblCol, Config.get().shadow);
                Gfx.text(c, tr, sub, x + (w - subW) / 2, y + 12, subCol, Config.get().shadow);
            }
        });

        ALL.add(new Module("ping", "Ping", "Signal-strength bars and color-coded server latency in ms.", "HUD", false, true, 4, 150) {
            private long lastCheckMs;
            private boolean cachedLocal = true;
            private int cachedMs, cachedValW, cachedUnitW;
            private String cachedVal = "LOCAL", cachedUnit = "";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                Config cfg = Config.get();
                var tr = Hud.tr();
                long now = System.currentTimeMillis();
                if (now - lastCheckMs > 500L || cachedValW == 0) {
                    lastCheckMs = now;
                    cachedLocal = mc.isInSingleplayer();
                    int ms = 0;
                    if (!cachedLocal) {
                        try {
                            if (mc.getNetworkHandler() != null && mc.player != null) {
                                PlayerListEntry e = mc.getNetworkHandler().getPlayerListEntry(mc.player.getUuid());
                                if (e != null) ms = e.getLatency();
                            }
                        } catch (Exception ignored) {}
                        if (ms <= 0) {
                            ServerInfo si = mc.getCurrentServerEntry();
                            if (si != null && si.ping > 0) ms = (int) si.ping;
                        }
                    }
                    cachedMs = ms;
                    cachedVal = cachedLocal ? "LOCAL" : (ms > 0 ? String.valueOf(ms) : "...");
                    cachedUnit = cachedLocal ? "" : " ms";
                    cachedValW = tr.getWidth(cachedVal);
                    cachedUnitW = cachedUnit.isEmpty() ? 0 : tr.getWidth(cachedUnit);
                }

                int ms = cachedMs;
                int bars = cachedLocal ? 4 : (ms <= 0 ? 1 : ms < 80 ? 4 : ms < 150 ? 3 : ms < 260 ? 2 : 1);
                int sigCol = cfg.dynamicColors
                        ? (cachedLocal || ms < 80 ? 0xFF34D399 : ms < 150 ? 0xFFA3E635 : ms < 260 ? 0xFFFBBF24 : 0xFFFB7185)
                        : cfg.accentColor();

                int signalW = 11;
                int innerW = signalW + 5 + cachedValW + cachedUnitW;
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int h = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, h);
                int cx = x + inset;

                int baseY = y + h - 4;
                for (int i = 0; i < 4; i++) {
                    int bh = 3 + i * 2;
                    int bx = cx + i * 3;
                    int col = i < bars ? sigCol : 0x2AFFFFFF;
                    c.fill(bx, baseY - bh, bx + 2, baseY, col);
                }

                int tx = cx + signalW + 5;
                Gfx.text(c, tr, cachedVal, tx, y + 4, cachedLocal ? sigCol : (cfg.dynamicColors ? sigCol : 0xFFF1F5F9), cfg.shadow);
                if (!cachedUnit.isEmpty()) {
                    Gfx.text(c, tr, cachedUnit, tx + cachedValW, y + 4, 0xFF94A3B8, cfg.shadow);
                }
                return size(totalW, h);
            }
        });

        ALL.add(new Module("armor", "Armor Status", "Obsidian Glass durability bars, percentage/points toggle, offhand tracking, and low warnings.", "HUD", true, true, 4, 172) {
            private final EquipmentSlot[] slots = {
                EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS,
                EquipmentSlot.FEET, EquipmentSlot.MAINHAND, EquipmentSlot.OFFHAND
            };
            private final List<ItemStack> items = new ArrayList<>(6);
            private final List<String> labels = new ArrayList<>(6);
            private final double[] ratios = new double[6];
            private int maxLabelW = 30;
            private long lastScanMs;
            private boolean lastPct;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                long now = System.currentTimeMillis();
                if (now - lastScanMs > 200L || cfg.armorPercent != lastPct) {
                    lastScanMs = now;
                    lastPct = cfg.armorPercent;
                    items.clear();
                    labels.clear();
                    maxLabelW = 30;
                    for (EquipmentSlot sl : slots) {
                        ItemStack st = mc.player.getEquippedStack(sl);
                        if (st.isEmpty()) continue;
                        int idx = items.size();
                        items.add(st);
                        if (st.isDamageable()) {
                            int max = Math.max(1, st.getMaxDamage());
                            int rem = Math.max(0, max - st.getDamage());
                            double r = rem / (double) max;
                            String lbl = cfg.armorPercent ? (Math.round(r * 100) + "%") : String.valueOf(rem);
                            labels.add(lbl);
                            ratios[idx] = r;
                            maxLabelW = Math.max(maxLabelW, tr.getWidth(lbl));
                        } else {
                            String lbl = st.getCount() > 1 ? "x" + st.getCount() : "x1";
                            labels.add(lbl);
                            ratios[idx] = -1.0;
                            maxLabelW = Math.max(maxLabelW, tr.getWidth(lbl));
                        }
                    }
                }
                if (items.isEmpty()) {
                    if (!editing) return size(0, 0);
                    return Hud.oneLine(c, x, y, "Armor Status");
                }

                int barW = Math.max(32, maxLabelW + 2);
                int totalW = Hud.cardInset() + 19 + barW + Hud.cardPadX();
                int totalH = items.size() * 17 + 5;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int pulseAlpha = 28 + (int) (Math.abs(Math.sin(now / 220.0)) * 45);

                // Pass 1: all backgrounds & durability bars
                for (int i = 0; i < items.size(); i++) {
                    double r = ratios[i];
                    int ry = y + 3 + i * 17;
                    if (r >= 0 && r < 0.15) {
                        Hud.round(c, cx - 1, ry, 19 + barW + 1, 16, Hud.withAlpha(0xFFFB7185, pulseAlpha));
                    }
                    if (r >= 0) {
                        int col = cfg.dynamicColors
                                ? Hud.tierColor(r >= 0.50 ? 1.0 : r >= 0.20 ? 0.5 : 0.1)
                                : 0xFFF1F5F9;
                        int trackY = ry + 12;
                        c.fill(cx + 19, trackY, cx + 19 + barW, trackY + 2, 0x26FFFFFF);
                        int fillW = Math.max(2, (int) Math.round(r * barW));
                        c.fill(cx + 19, trackY, cx + 19 + fillW, trackY + 2, col);
                    }
                }

                // Pass 2: all item icons together
                for (int i = 0; i < items.size(); i++) {
                    c.drawItem(items.get(i), cx, y + 3 + i * 17);
                }

                // Pass 3: all text labels together
                for (int i = 0; i < items.size(); i++) {
                    double r = ratios[i];
                    int ry = y + 3 + i * 17;
                    if (r >= 0) {
                        int col = cfg.dynamicColors
                                ? Hud.tierColor(r >= 0.50 ? 1.0 : r >= 0.20 ? 0.5 : 0.1)
                                : 0xFFF1F5F9;
                        Gfx.text(c, tr, labels.get(i), cx + 19, ry + 2, col, cfg.shadow);
                    } else {
                        Gfx.text(c, tr, labels.get(i), cx + 19, ry + 4, 0xFFCBD5E1, cfg.shadow);
                    }
                }
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("effects", "Potion Effects", "Color-coded potion badges, right-aligned timers, and live duration bars.", "HUD", true, true, 4, 260) {
            private final java.util.Map<String, Integer> maxDur = new java.util.HashMap<>();
            private final java.util.Set<String> activeKeys = new java.util.HashSet<>();
            private final List<String> names = new ArrayList<>();
            private final List<String> times = new ArrayList<>();
            private final List<Integer> timeW = new ArrayList<>();
            private final List<Integer> colors = new ArrayList<>();
            private final List<Boolean> helpful = new ArrayList<>();
            private final List<Float> progress = new ArrayList<>();
            private final List<Boolean> urgent = new ArrayList<>();
            private int maxNameW, maxTimeW;
            private long lastScanMs;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                long now = System.currentTimeMillis();

                if (now - lastScanMs > 200L) {
                    lastScanMs = now;
                    names.clear();
                    times.clear();
                    timeW.clear();
                    colors.clear();
                    helpful.clear();
                    progress.clear();
                    urgent.clear();
                    activeKeys.clear();
                    maxNameW = 0;
                    maxTimeW = 0;

                    for (StatusEffectInstance e : mc.player.getStatusEffects()) {
                        String n = Compat.effectName(e);
                        int amp = e.getAmplifier() + 1;
                        String fullName = n + (amp > 1 ? " " + roman(amp) : "");
                        int dur = e.getDuration();
                        String time = dur < 0 ? "inf" : String.format("%d:%02d", dur / 1200, (dur / 20) % 60);
                        float pct = 1f;
                        if (dur >= 0) {
                            String key = n + ":" + amp;
                            activeKeys.add(key);
                            int prevMax = maxDur.getOrDefault(key, dur);
                            if (dur > prevMax) prevMax = dur;
                            maxDur.put(key, Math.max(20, prevMax));
                            pct = Math.max(0f, Math.min(1f, dur / (float) Math.max(20, prevMax)));
                        }
                        names.add(fullName);
                        times.add(time);
                        int tw = tr.getWidth(time);
                        timeW.add(tw);
                        maxNameW = Math.max(maxNameW, tr.getWidth(fullName));
                        maxTimeW = Math.max(maxTimeW, tw);
                        colors.add(Compat.effectColor(e));
                        helpful.add(Compat.effectHelpful(e));
                        progress.add(pct);
                        urgent.add(dur >= 0 && dur < 200);
                    }
                    if (!maxDur.isEmpty()) maxDur.keySet().retainAll(activeKeys);
                }

                boolean preview = names.isEmpty();
                if (preview && !editing) return size(0, 0);
                int count = preview ? 2 : names.size();
                if (preview) {
                    maxNameW = tr.getWidth("Fire Resistance");
                    maxTimeW = tr.getWidth("2:30");
                }
                int innerW = Math.max(102, 12 + maxNameW + 10 + maxTimeW);
                int rowH = cfg.potionBars ? 16 : 12;
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = 5 + count * rowH;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                boolean flash = (now / 350) % 2 == 0;

                // Pass 1: badges & duration bars
                for (int i = 0; i < count; i++) {
                    int ry = y + 3 + i * rowH;
                    int pCol = preview ? (i == 0 ? 0xFF38BDF8 : 0xFFFF7A45) : colors.get(i);
                    boolean good = preview || helpful.get(i);
                    float pct = preview ? (i == 0 ? 0.75f : 0.48f) : progress.get(i);
                    c.fill(cx, ry + 1, cx + 7, ry + 8, good ? Hud.withAlpha(pCol, 0xEE) : 0xFFFB7185);
                    if (cfg.potionBars) {
                        int by = ry + 11;
                        c.fill(cx, by, cx + innerW, by + 2, 0x22FFFFFF);
                        int fw = Math.max(2, Math.round(innerW * pct));
                        c.fill(cx, by, cx + fw, by + 2, Hud.withAlpha(pCol, 0xEA));
                    }
                }
                // Pass 2: all text
                for (int i = 0; i < count; i++) {
                    int ry = y + 3 + i * rowH;
                    String nm = preview ? (i == 0 ? "Speed II" : "Fire Resistance") : names.get(i);
                    String tm = preview ? (i == 0 ? "1:45" : "2:30") : times.get(i);
                    int tw = preview ? tr.getWidth(tm) : timeW.get(i);
                    boolean good = preview || helpful.get(i);
                    boolean urg = !preview && urgent.get(i);
                    int nameCol = good ? 0xFFF1F5F9 : 0xFFFDA4AF;
                    int tmCol = urg ? (flash ? 0xFFFB7185 : 0xFFFCA5A5) : 0xFFCBD5E1;
                    Gfx.text(c, tr, nm, cx + 12, ry + 1, nameCol, cfg.shadow);
                    Gfx.text(c, tr, tm, cx + innerW - tw, ry + 1, tmCol, cfg.shadow);
                }
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("memory", "Memory", "Live JVM heap bar, allocated vs. used MB, color pressure tiers, and GC flash.", "HUD", true, true, 4, 120) {
            private long lastCheckMs, lastUsedMb, gcFlashUntil, cachedUsedMb, cachedTotalMb, cachedMaxMb = 1;
            private int headW = -1, pctW, detailW, innerW = 106;
            private String pctStr = "0%", detail = "0/0 MB";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                Config cfg = Config.get();
                var tr = Hud.tr();
                if (headW < 0) headW = tr.getWidth("MEM ");
                long now = System.currentTimeMillis();
                if (now - lastCheckMs > 500L || pctW == 0) {
                    lastCheckMs = now;
                    Runtime r = Runtime.getRuntime();
                    cachedTotalMb = Math.max(1L, r.totalMemory() >> 20);
                    cachedUsedMb = Math.max(0L, (r.totalMemory() - r.freeMemory()) >> 20);
                    cachedMaxMb = Math.max(1L, r.maxMemory() >> 20);
                    if (lastUsedMb - cachedUsedMb > 48L) {
                        gcFlashUntil = now + 900L;
                    }
                    lastUsedMb = cachedUsedMb;
                    int cachedPct = (int) Math.min(100L, (cachedUsedMb * 100L) / cachedMaxMb);
                    pctStr = cachedPct + "%";
                    detail = cachedUsedMb + "/" + cachedMaxMb + " MB";
                    pctW = tr.getWidth(pctStr);
                    detailW = tr.getWidth(detail);
                    innerW = Math.max(106, headW + pctW + tr.getWidth("   ") + detailW);
                }

                int pct = (int) Math.min(100L, (cachedUsedMb * 100L) / cachedMaxMb);
                int memCol = cfg.dynamicColors
                        ? Hud.tierColor(pct < 65 ? 1.0 : pct < 82 ? 0.5 : 0.1)
                        : cfg.accentColor();

                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 13;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                // Pass 1: heap bars & GC dot
                int barY = y + tr.fontHeight + 6;
                int barH = 4;
                Hud.round(c, cx, barY, innerW, barH, 0x24FFFFFF);
                int allocW = Math.max(2, Math.min(innerW, (int) Math.round((cachedTotalMb / (double) cachedMaxMb) * innerW)));
                Hud.round(c, cx, barY, allocW, barH, 0x3694A3B8);
                int usedW = Math.max(2, Math.min(innerW, (int) Math.round((cachedUsedMb / (double) cachedMaxMb) * innerW)));
                Hud.round(c, cx, barY, usedW, barH, memCol);
                if (now < gcFlashUntil) {
                    Hud.dot(c, cx + headW + pctW + 4, y + 6, 0xFF38BDF8);
                }

                // Pass 2: text
                Gfx.text(c, tr, "MEM ", cx, y + 4, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, pctStr, cx + headW, y + 4, memCol, cfg.shadow);
                Gfx.text(c, tr, detail, rx - detailW, y + 4, 0xFFCBD5E1, cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("clock", "Clock", "12h/24h real-time clock with ticking indicator dot and day tag.", "HUD", false, true, 4, 198) {
            private final DateTimeFormatter fmt24 = DateTimeFormatter.ofPattern("HH:mm:ss");
            private final DateTimeFormatter fmt12 = DateTimeFormatter.ofPattern("hh:mm:ss");
            private long lastEpochSec = -1L;
            private boolean last24h, tickOn;
            private String cachedTime = "00:00:00", cachedTag = "24H";
            private int timeW, tagW;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                Config cfg = Config.get();
                var tr = Hud.tr();
                long sec = System.currentTimeMillis() / 1000L;
                if (sec != lastEpochSec || cfg.clock24h != last24h || timeW == 0) {
                    lastEpochSec = sec;
                    last24h = cfg.clock24h;
                    LocalTime now = LocalTime.now();
                    cachedTime = now.format(cfg.clock24h ? fmt24 : fmt12);
                    cachedTag = cfg.clock24h ? "24H" : (now.getHour() < 12 ? "AM" : "PM");
                    tickOn = (sec & 1L) == 0L;
                    timeW = tr.getWidth(cachedTime);
                    tagW = tr.getWidth(cachedTag);
                }

                int innerW = 8 + timeW + 8 + tagW;
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, tickOn ? cfg.accentColor() : 0x4494A3B8);
                Gfx.text(c, tr, cachedTime, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, cachedTag, rx - tagW, y + 4, cfg.accentColor(), cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("direction", "Direction", "Scrolling Lunar-style compass strip with degrees, ticks, and waypoint bearing.", "HUD", false, true, 4, 220) {
            private final String[] dirs = {"N", "NE", "E", "SE", "S", "SW", "W", "NW"};
            private final int[] dirW = new int[8];
            private boolean widthsReady;
            private int lastDeg = -1, headerW;
            private String header = "0° N";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                if (!widthsReady) {
                    widthsReady = true;
                    for (int i = 0; i < 8; i++) dirW[i] = tr.getWidth(dirs[i]);
                }

                float bearing = (((mc.player.getYaw() + 180f) % 360f) + 360f) % 360f;
                int degInt = Math.floorMod(Math.round(bearing), 360);
                if (degInt != lastDeg || headerW == 0) {
                    lastDeg = degInt;
                    String dirTag = dirs[Math.floorMod((degInt + 22) / 45, 8)];
                    header = degInt + "° " + dirTag;
                    headerW = tr.getWidth(header);
                }

                int totalW = 158;
                int totalH = 24;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int tapeLeft = x + inset;
                int tapeRight = x + totalW - Hud.cardPadX();
                int midX = (tapeLeft + tapeRight) / 2;

                c.fill(midX, y + 11, midX + 1, y + 14, cfg.accentColor());
                float pxPerDeg = 1.15f;
                int stripY = y + 14;
                c.fill(tapeLeft, stripY + 8, tapeRight, stripY + 9, 0x1AFFFFFF);

                // Intermediate 22.5-deg midpoint ticks between cardinals (max ~3 visible fills per frame)
                for (int i = 0; i < 8; i++) {
                    float d = i * 45f + 22.5f;
                    float diff = ((d - bearing + 540f) % 360f) - 180f;
                    int px = Math.round(midX + diff * pxPerDeg);
                    if (px >= tapeLeft + 3 && px <= tapeRight - 3) {
                        c.fill(px, stripY + 4, px + 1, stripY + 8, 0x44CBD5E1);
                    }
                }
                int[] wp = cfg.waypoint;
                if (wp != null) {
                    double dx = (wp[0] + 0.5) - mc.player.getX();
                    double dz = (wp[2] + 0.5) - mc.player.getZ();
                    float wpDeg = (float) Math.toDegrees(Math.atan2(dx, -dz));
                    float diff = ((wpDeg - bearing + 540f) % 360f) - 180f;
                    int wx = Math.round(midX + diff * pxPerDeg);
                    if (wx >= tapeLeft + 2 && wx <= tapeRight - 2) {
                        c.fill(wx - 1, stripY + 1, wx + 2, stripY + 5, 0xFFFBBF24);
                    }
                }

                Gfx.text(c, tr, header, midX - headerW / 2, y + 2, cfg.accentColor(), cfg.shadow);
                for (int i = 0; i < 8; i++) {
                    int d = i * 45;
                    float diff = ((d - bearing + 540f) % 360f) - 180f;
                    int px = Math.round(midX + diff * pxPerDeg);
                    int w = dirW[i];
                    int lx = px - w / 2;
                    if (lx >= tapeLeft && lx + w <= tapeRight) {
                        int col = (d % 90 == 0) ? 0xFFF1F5F9 : 0xFF94A3B8;
                        Gfx.text(c, tr, dirs[i], lx, stripY, col, cfg.shadow);
                    }
                }
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("day", "Day Counter", "World day counter with in-game clock, sun/moon indicator, and day-night cycle bar.", "HUD", false, true, 4, 240) {
            private long lastDay = -1;
            private int lastHour = -1, lastMin = -1, dayW, clockW;
            private String dayTxt = "DAY 1", clockTxt = "06:00";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.world == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();

                long totalTicks;
                Features.bypassTimeOverride = true;
                try {
                    totalTicks = mc.world.getTimeOfDay();
                } finally {
                    Features.bypassTimeOverride = false;
                }
                long day = totalTicks / 24000L + 1;
                long tickInDay = Math.floorMod(totalTicks, 24000L);
                long shifted = (tickInDay + 6000L) % 24000L;
                int mcHour = (int) (shifted / 1000L);
                int mcMin = (int) ((shifted % 1000L) * 60L / 1000L);
                boolean isDay = tickInDay < 12000L;
                float cyclePct = tickInDay / 24000f;

                if (day != lastDay || dayW == 0) {
                    lastDay = day;
                    dayTxt = "DAY " + day;
                    dayW = tr.getWidth(dayTxt);
                }
                if (mcHour != lastHour || mcMin != lastMin || clockW == 0) {
                    lastHour = mcHour;
                    lastMin = mcMin;
                    clockTxt = String.format(java.util.Locale.ROOT, "%02d:%02d", mcHour, mcMin);
                    clockW = tr.getWidth(clockTxt);
                }
                int phaseCol = isDay ? (tickInDay > 11000L ? 0xFFF97316 : 0xFFFBBF24) : 0xFF38BDF8;

                int innerW = Math.max(92, 8 + dayW + 10 + clockW);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 12;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, phaseCol);
                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 2, 0x22FFFFFF);
                c.fill(cx, barY, cx + Math.max(2, Math.round(innerW * cyclePct)), barY + 2, phaseCol);

                Gfx.text(c, tr, dayTxt, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, clockTxt, rx - clockW, y + 4, phaseCol, cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("server", "Server Address", "Displays server host or Singleplayer with live player count badge.", "HUD", false, true, 4, 282) {
            private long lastCheckMs;
            private String cachedAddr = "Singleplayer", cachedMeta = "LOCAL";
            private int addrW, metaW;
            private boolean cachedLocal = true;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                Config cfg = Config.get();
                var tr = Hud.tr();
                long now = System.currentTimeMillis();
                if (now - lastCheckMs > 500L || addrW == 0) {
                    lastCheckMs = now;
                    ServerInfo si = mc.getCurrentServerEntry();
                    cachedLocal = si == null;
                    String addr = cachedLocal ? "Singleplayer" : si.address;
                    if (addr.length() > 24) addr = addr.substring(0, 23) + "..";
                    cachedAddr = addr;
                    int players = 0;
                    try {
                        if (mc.getNetworkHandler() != null) players = mc.getNetworkHandler().getPlayerList().size();
                    } catch (Throwable ignored) {}
                    cachedMeta = cachedLocal ? "LOCAL" : (players > 0 ? players + " ON" : "MP");
                    addrW = tr.getWidth(cachedAddr);
                    metaW = tr.getWidth(cachedMeta);
                }
                int badgeCol = cachedLocal ? 0xFF38BDF8 : 0xFF34D399;

                int innerW = 8 + addrW + 10 + metaW;
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, badgeCol);
                Gfx.text(c, tr, cachedAddr, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, cachedMeta, rx - metaW, y + 4, badgeCol, cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("speed", "Speed", "Horizontal & 3D velocity speedometer with acceleration colors and pace meter.", "HUD", false, true, 260, 4) {
            private double x, yPos, z, speed, smooth, prevSmooth;
            private boolean sampled;
            private String cachedNum = "0.00";
            private int unitW = -1, numW;

            @Override
            public void tick(MinecraftClient mc) {
                if (mc.player == null) { sampled = false; speed = smooth = prevSmooth = 0; cachedNum = "0.00"; numW = 0; return; }
                double nx = mc.player.getX(), ny = mc.player.getY(), nz = mc.player.getZ();
                if (sampled) {
                    double dx = nx - x, dy = ny - yPos, dz = nz - z;
                    double inst = (mc.player.getAbilities().flying || Math.abs(dy) > 0.35)
                            ? Math.sqrt(dx * dx + dy * dy + dz * dz) * 20.0
                            : Math.sqrt(dx * dx + dz * dz) * 20.0;
                    speed = Math.min(120.0, inst);
                    prevSmooth = smooth;
                    smooth = smooth + (speed - smooth) * 0.35;
                    cachedNum = String.format(java.util.Locale.ROOT, "%.2f", smooth);
                    numW = 0;
                }
                x = nx; yPos = ny; z = nz; sampled = true;
            }

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                if (unitW < 0) unitW = tr.getWidth(" b/s");

                double val = editing && smooth < 0.05 ? 5.61 : smooth;
                String num = editing && smooth < 0.05 ? "5.61" : cachedNum;
                int nw = (editing && smooth < 0.05) ? tr.getWidth(num) : (numW > 0 ? numW : (numW = tr.getWidth(num)));
                String tag = mc.player.getAbilities().flying ? "FLY"
                        : val > 11.5 ? "BOOST"
                        : mc.player.isSprinting() ? "SPRINT" : "WALK";
                int tagW = tr.getWidth(tag);

                int innerW = Math.max(96, nw + unitW + 10 + tagW);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 12;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                int valCol = !cfg.dynamicColors ? 0xFFF1F5F9
                        : (val - prevSmooth > 0.08 ? 0xFF34D399 : (prevSmooth - val > 0.12 ? 0xFFFBBF24 : 0xFFF1F5F9));

                double scaleMax = val > 12.0 ? 35.0 : 12.0;
                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 2, 0x22FFFFFF);
                int fw = val < 0.05 ? 0 : Math.max(2, Math.min(innerW, (int) Math.round((val / scaleMax) * innerW)));
                if (fw > 0) c.fill(cx, barY, cx + fw, barY + 2, cfg.dynamicColors ? valCol : cfg.accentColor());

                Gfx.text(c, tr, num, cx, y + 4, valCol, cfg.shadow);
                Gfx.text(c, tr, " b/s", cx + nw, y + 4, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, tag, rx - tagW, y + 4, cfg.accentColor(), cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("saturation", "Saturation", "AppleSkin-style golden saturation & hunger bars with sprint threshold alert.", "HUD", false, true, 260, 26) {
            private int lastSat10 = -1, lastFood = -1, sLblW = -1, sValW, fValW;
            private String sVal = "0.0", fVal = "0/20";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                if (sLblW < 0) sLblW = tr.getWidth("SAT ");
                var hm = mc.player.getHungerManager();
                float sat = Math.max(0f, Math.min(20f, hm.getSaturationLevel()));
                int food = Math.max(0, Math.min(20, hm.getFoodLevel()));
                int sat10 = Math.round(sat * 10f);
                if (sat10 != lastSat10 || sValW == 0) {
                    lastSat10 = sat10;
                    sVal = (sat10 / 10) + "." + (sat10 % 10);
                    sValW = tr.getWidth(sVal);
                }
                if (food != lastFood || fValW == 0) {
                    lastFood = food;
                    fVal = food + "/20";
                    fValW = tr.getWidth(fVal);
                }

                int innerW = Math.max(96, sLblW + sValW + 10 + fValW);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 13;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();
                int fCol = cfg.dynamicColors ? (food <= 6 ? 0xFFFB7185 : food <= 14 ? 0xFF38BDF8 : 0xFF34D399) : 0xFFCBD5E1;

                Hud.dot(c, cx, y + 6, 0xFFFBBF24);
                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 3, 0x22FFFFFF);
                int foodW = Math.round((food / 20f) * innerW);
                if (foodW > 0) c.fill(cx, barY, cx + foodW, barY + 3, Hud.withAlpha(fCol, 0xB8));
                int satW = Math.round((sat / 20f) * innerW);
                if (satW > 0) c.fill(cx, barY + 1, cx + satW, barY + 3, 0xFFFBBF24);

                Gfx.text(c, tr, "SAT ", cx + 7, y + 4, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, sVal, cx + 7 + sLblW, y + 4, 0xFFFBBF24, cfg.shadow);
                Gfx.text(c, tr, fVal, rx - fValW, y + 4, fCol, cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("itemcount", "Item Counter", "Held item icon, current stack vs. total inventory supply (plus ammo for bows).", "HUD", false, true, 260, 48) {
            private long lastScanMs;
            private ItemStack cachedHeld = ItemStack.EMPTY;
            private String cachedName = "", cachedSub = "";
            private int nameW, subW;
            private boolean cachedRanged;
            private int cachedArrows;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                ItemStack held = mc.player.getMainHandStack();
                if (held.isEmpty()) {
                    if (!editing) return size(0, 0);
                    return Hud.oneLine(c, x, y, "Item Counter");
                }

                long now = System.currentTimeMillis();
                if (now - lastScanMs > 120L || held.getItem() != cachedHeld.getItem() || held.getCount() != cachedHeld.getCount() || nameW == 0) {
                    lastScanMs = now;
                    cachedHeld = held.copy();
                    var inv = mc.player.getInventory();
                    int totalSame = 0;
                    int arrows = 0;
                    boolean ranged = held.getItem() instanceof net.minecraft.item.BowItem
                            || held.getItem() instanceof net.minecraft.item.CrossbowItem;
                    for (int i = 0; i < inv.size(); i++) {
                        ItemStack st = inv.getStack(i);
                        if (st.isEmpty()) continue;
                        if (st.getItem() == held.getItem()) totalSame += st.getCount();
                        if (ranged && (st.getItem() instanceof net.minecraft.item.ArrowItem
                                || (held.getItem() instanceof net.minecraft.item.CrossbowItem && st.getItem() == net.minecraft.item.Items.FIREWORK_ROCKET))) {
                            arrows += st.getCount();
                        }
                    }
                    String name = held.getName().getString();
                    if (name.length() > 18) name = name.substring(0, 17) + "..";
                    cachedName = name;
                    cachedRanged = ranged;
                    cachedArrows = arrows;
                    cachedSub = ranged ? ("AMMO " + arrows) : ("STACK " + held.getCount() + " | TOTAL " + totalSame);
                    nameW = tr.getWidth(cachedName);
                    subW = tr.getWidth(cachedSub);
                }

                int textW = Math.max(nameW, subW);
                int totalW = Hud.cardInset() + 20 + textW + Hud.cardPadX();
                int totalH = Math.max(22, tr.fontHeight * 2 + 7);
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;

                c.drawItem(held, cx, y + (totalH - 16) / 2);
                Gfx.text(c, tr, cachedName, cx + 20, y + 3, 0xFFF1F5F9, cfg.shadow);
                int subCol = cachedRanged && cachedArrows == 0 ? 0xFFFB7185 : cfg.accentColor();
                Gfx.text(c, tr, cachedSub, cx + 20, y + 4 + tr.fontHeight, subCol, cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("biome", "Biome", "Clean formatted biome name with environment accent color and dimension tag.", "HUD", false, true, 260, 70) {
            private long lastCheckMs;
            private String cachedName = "Unknown", cachedDimTag = "OW";
            private int nameW, dimW, cachedEnvCol = 0xFF34D399;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null || mc.world == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();

                long now = System.currentTimeMillis();
                if (now - lastCheckMs > 250L || nameW == 0) {
                    lastCheckMs = now;
                    String raw = mc.world.getBiome(mc.player.getBlockPos()).getKey()
                            .map(k -> k.getValue().getPath()).orElse("unknown");
                    String[] parts = raw.split("_");
                    StringBuilder nice = new StringBuilder();
                    for (String p : parts) {
                        if (p.isEmpty()) continue;
                        if (nice.length() > 0) nice.append(' ');
                        nice.append(Character.toUpperCase(p.charAt(0))).append(p.substring(1));
                    }
                    cachedName = nice.isEmpty() ? "Unknown" : nice.toString();

                    String dim = mc.world.getRegistryKey().getValue().getPath();
                    cachedDimTag = "the_nether".equals(dim) ? "NETHER" : "the_end".equals(dim) ? "END" : "OW";
                    if (raw.contains("nether") || raw.contains("crimson") || raw.contains("basalt") || raw.contains("soul")) cachedEnvCol = 0xFFFB7185;
                    else if (raw.contains("end") || raw.contains("deep_dark") || raw.contains("mushroom")) cachedEnvCol = 0xFFA78BFA;
                    else if (raw.contains("snow") || raw.contains("ice") || raw.contains("frozen") || raw.contains("ocean") || raw.contains("cold")) cachedEnvCol = 0xFF38BDF8;
                    else if (raw.contains("desert") || raw.contains("badlands") || raw.contains("savanna") || raw.contains("mesa")) cachedEnvCol = 0xFFFBBF24;
                    else cachedEnvCol = 0xFF34D399;
                    nameW = tr.getWidth(cachedName);
                    dimW = tr.getWidth(cachedDimTag);
                }
                int envCol = cfg.dynamicColors ? cachedEnvCol : cfg.accentColor();

                int innerW = 8 + nameW + 10 + dimW;
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, envCol);
                Gfx.text(c, tr, cachedName, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, cachedDimTag, rx - dimW, y + 4, envCol, cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("light", "Light Level", "Block & sky light meter with 1.18+ mob-spawnable block warning.", "HUD", false, true, 260, 92) {
            private long lastCheckMs;
            private int cachedBlock = -1, cachedSky = -1, leftW, statusW;
            private String left = "BL 0  SL 0", status = "SPAWN";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null || mc.world == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                long now = System.currentTimeMillis();
                if (now - lastCheckMs > 120L || cachedBlock < 0) {
                    lastCheckMs = now;
                    var pos = mc.player.getBlockPos();
                    int block = mc.world.getLightLevel(net.minecraft.world.LightType.BLOCK, pos);
                    int sky = mc.world.getLightLevel(net.minecraft.world.LightType.SKY, pos);
                    if (block != cachedBlock || sky != cachedSky || leftW == 0) {
                        cachedBlock = block;
                        cachedSky = sky;
                        left = "BL " + block + "  SL " + sky;
                        status = block == 0 ? "SPAWN" : block <= 7 ? "DIM" : "SAFE";
                        leftW = tr.getWidth(left);
                        statusW = tr.getWidth(status);
                    }
                }
                int block = cachedBlock;
                int stCol = block == 0 ? 0xFFFB7185 : block <= 7 ? 0xFFFBBF24 : 0xFF34D399;

                int innerW = Math.max(96, leftW + 10 + statusW);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 12;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 2, 0x22FFFFFF);
                if (block > 0) {
                    int fw = Math.max(2, Math.round((block / 15f) * innerW));
                    c.fill(cx, barY, cx + fw, barY + 2, cfg.dynamicColors ? stCol : cfg.accentColor());
                }

                Gfx.text(c, tr, left, cx, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, status, rx - statusW, y + 4, cfg.dynamicColors ? stCol : cfg.accentColor(), cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("reachdisplay", "Crosshair Reach", "Shows live target distance below the crosshair and a crisp outlined hitmarker on hit.", "HUD", true, false, 0, 0) {
            @Override
            public void onToggle(boolean on) {
                Features.reachDisplayOn = on;
            }
        });

        ALL.add(new Module("durabilityalerts", "Durability Alerts", "Pulsing low-durability gear alert with item icons, % left, and warning bars.", "HUD", false, true, 260, 136) {
            private final List<ItemStack> warn = new ArrayList<>();
            private final List<String> lines = new ArrayList<>();
            private int maxTextW = 74, lowW = -1;
            private long lastScanMs;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                if (lowW < 0) lowW = tr.getWidth("LOW ");

                long now = System.currentTimeMillis();
                if (now - lastScanMs > 200L) {
                    lastScanMs = now;
                    warn.clear();
                    lines.clear();
                    maxTextW = 74;
                    var inv = mc.player.getInventory();
                    for (int i = 0; i < inv.size() && warn.size() < 4; i++) {
                        ItemStack st = inv.getStack(i);
                        if (st.isEmpty() || !st.isDamageable()) continue;
                        int max = Math.max(1, st.getMaxDamage());
                        int rem = Math.max(0, max - st.getDamage());
                        if (rem <= Math.max(2, (int) (max * 0.15))) {
                            warn.add(st);
                            int pct = Math.max(0, Math.round(rem * 100f / max));
                            String s = rem + " (" + pct + "%)";
                            lines.add(s);
                            maxTextW = Math.max(maxTextW, lowW + tr.getWidth(s));
                        }
                    }
                }

                if (warn.isEmpty()) {
                    if (!editing) return size(0, 0);
                    return Hud.oneLine(c, x, y, "Durability Alerts (<=15%)");
                }

                int totalW = Hud.cardInset() + 20 + maxTextW + Hud.cardPadX();
                int totalH = 6 + warn.size() * 17;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int pulseAlpha = 26 + (int) (Math.abs(Math.sin(now / 220.0)) * 55);

                // Pass 1: backgrounds & bars
                for (int i = 0; i < warn.size(); i++) {
                    ItemStack st = warn.get(i);
                    int max = Math.max(1, st.getMaxDamage());
                    int rem = Math.max(0, max - st.getDamage());
                    double ratio = rem / (double) max;
                    int ry = y + 3 + i * 17;
                    Hud.round(c, cx - 1, ry, 20 + maxTextW, 16, Hud.withAlpha(0xFFFB7185, pulseAlpha));
                    c.fill(cx + 20, ry + 12, cx + 20 + maxTextW, ry + 14, 0x26FFFFFF);
                    c.fill(cx + 20, ry + 12, cx + 20 + Math.max(2, (int) Math.round(ratio * maxTextW)), ry + 14, 0xFFFB7185);
                }
                // Pass 2: items
                for (int i = 0; i < warn.size(); i++) {
                    c.drawItem(warn.get(i), cx, y + 3 + i * 17);
                }
                // Pass 3: text
                for (int i = 0; i < warn.size(); i++) {
                    int ry = y + 3 + i * 17;
                    Gfx.text(c, tr, "LOW", cx + 20, ry + 2, 0xFFFB7185, cfg.shadow);
                    Gfx.text(c, tr, lines.get(i), cx + 20 + lowW, ry + 2, 0xFFF1F5F9, cfg.shadow);
                }
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("targethealth", "Target Health", "Shows a clean health bar above entities' heads within a 20-block radius.", "HUD", true, false, 0, 0) {
            @Override
            public void onToggle(boolean on) {
                Features.targetHealthOn = on;
            }
        });

        ALL.add(new Module("tnttimer", "TNT Timer", "3D countdown & fuse bar over primed TNT plus nearest-fuse HUD alert.", "HUD", false, true, 260, 246) {
            private int lastDeci = -1, lblW = -1, timeW;
            private String cachedTime = "2.4s";

            @Override
            public void onToggle(boolean on) {
                Features.tntTimerOn = on;
            }

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null || mc.world == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                if (lblW < 0) lblW = tr.getWidth("TNT ");

                TntEntity tnt = Hud.nearestTnt();
                if (tnt == null && !editing) return size(0, 0);

                int ticks = tnt == null ? 48 : Math.max(0, tnt.getFuse());
                int deci = Math.max(0, (ticks + 1) / 2);
                if (deci != lastDeci || timeW == 0) {
                    lastDeci = deci;
                    cachedTime = (deci / 10) + "." + (deci % 10) + "s";
                    timeW = tr.getWidth(cachedTime);
                }
                double sec = ticks / 20.0;
                float ratio = Math.max(0f, Math.min(1f, ticks / 80f));
                int col = sec < 1.0 ? 0xFFFB7185 : sec < 2.0 ? 0xFFFBBF24 : 0xFF34D399;

                int innerW = Math.max(76, lblW + timeW + 8);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 12;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 2, 0x22FFFFFF);
                c.fill(cx, barY, cx + Math.max(2, Math.round(innerW * ratio)), barY + 2, col);

                Gfx.text(c, tr, "TNT ", cx, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, cachedTime, rx - timeW, y + 4, col, cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("packdisplay", "Pack Display", "Clean list of active custom resource packs (hiding built-in defaults).", "HUD", false, true, 260, 268) {
            private long lastCheckMs;
            private final List<String> cachedPacks = new ArrayList<>();
            private String cachedCnt = "0", cachedMore = "";
            private int maxW = 88, cntW;
            private java.lang.reflect.Method profilesM, getIdM;
            private boolean methodsSearched;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                Config cfg = Config.get();
                var tr = Hud.tr();
                long now = System.currentTimeMillis();
                if (now - lastCheckMs > 2000L || cachedPacks.isEmpty()) {
                    lastCheckMs = now;
                    cachedPacks.clear();
                    try {
                        Object manager = mc.getResourcePackManager();
                        if (!methodsSearched) {
                            methodsSearched = true;
                            profilesM = manager.getClass().getMethod("getEnabledProfiles");
                        }
                        if (profilesM != null) {
                            Object value = profilesM.invoke(manager);
                            if (value instanceof java.util.Collection<?> profiles) {
                                for (Object profile : profiles) {
                                    if (getIdM == null) getIdM = profile.getClass().getMethod("getId");
                                    String raw = getIdM.invoke(profile).toString();
                                    if ("vanilla".equals(raw) || "fabric".equals(raw) || "fabric-api".equals(raw) || raw.startsWith("fabric-")) continue;
                                    if (raw.startsWith("file/")) raw = raw.substring(5);
                                    if (raw.endsWith(".zip")) raw = raw.substring(0, raw.length() - 4);
                                    if (raw.length() > 24) raw = raw.substring(0, 23) + "..";
                                    cachedPacks.add(raw);
                                }
                            }
                        }
                    } catch (Throwable ignored) {}
                    if (cachedPacks.isEmpty()) {
                        cachedPacks.add("Vanilla Default");
                        cachedCnt = "0";
                    } else {
                        cachedCnt = String.valueOf(cachedPacks.size());
                    }
                    int shown = Math.min(3, cachedPacks.size());
                    maxW = Math.max(88, tr.getWidth("PACKS  " + cachedCnt));
                    for (int i = 0; i < shown; i++) maxW = Math.max(maxW, 8 + tr.getWidth(cachedPacks.get(i)));
                    cachedMore = cachedPacks.size() > 3 ? "+" + (cachedPacks.size() - 3) + " more" : "";
                    if (!cachedMore.isEmpty()) maxW = Math.max(maxW, tr.getWidth(cachedMore));
                    cntW = tr.getWidth(cachedCnt);
                }

                int shown = Math.min(3, cachedPacks.size());
                int rows = 1 + shown + (cachedPacks.size() > 3 ? 1 : 0);
                int lh = tr.fontHeight + 2;
                int totalW = Hud.cardInset() + maxW + Hud.cardPadX();
                int totalH = 5 + rows * lh;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                for (int i = 0; i < shown; i++) {
                    Hud.dot(c, cx, y + 4 + (i + 1) * lh + 2, cfg.accentColor());
                }
                Gfx.text(c, tr, "PACKS", cx, y + 4, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, cachedCnt, rx - cntW, y + 4, cfg.accentColor(), cfg.shadow);
                for (int i = 0; i < shown; i++) {
                    Gfx.text(c, tr, cachedPacks.get(i), cx + 8, y + 4 + (i + 1) * lh, 0xFFF1F5F9, cfg.shadow);
                }
                if (!cachedMore.isEmpty()) {
                    Gfx.text(c, tr, cachedMore, cx + 8, y + 4 + (shown + 1) * lh, 0xFF64748B, cfg.shadow);
                }
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("waypoint", "Waypoint", "Press X to save a waypoint with 3D world marker, compass pip, and live distance.", "Utility", false, true, 260, 202) {
            private int lastDist = -2, wpX = Integer.MIN_VALUE, wpY, wpZ, distW, innerW = 94;
            private String cachedDist = "HERE", cachedCoords = "0 0 0";

            @Override
            public void onToggle(boolean on) {
                Features.waypointOn = on;
            }

            @Override
            public void tick(MinecraftClient mc) {
                if (isEnabled() && mc.player != null && mc.currentScreen == null && Features.waypointKey != null) {
                    while (Features.waypointKey.wasPressed()) {
                        int[] wp = new int[]{mc.player.getBlockX(), mc.player.getBlockY(), mc.player.getBlockZ()};
                        Config.get().waypoint = wp;
                        Config.save();
                        Chat.info("Waypoint saved at " + wp[0] + ", " + wp[1] + ", " + wp[2]);
                    }
                }
            }

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                Config cfg = Config.get();
                var tr = Hud.tr();
                int[] p = cfg.waypoint;
                if (mc.player == null || p == null) {
                    if (!editing) return size(0, 0);
                    return Hud.oneLine(c, x, y, "Waypoint (press X)");
                }
                int dInt = (int) Math.round(Math.sqrt(mc.player.squaredDistanceTo(p[0] + .5, p[1] + .5, p[2] + .5)));
                if (dInt != lastDist || p[0] != wpX || p[1] != wpY || p[2] != wpZ || distW == 0) {
                    lastDist = dInt;
                    wpX = p[0]; wpY = p[1]; wpZ = p[2];
                    cachedDist = dInt < 5 ? "HERE" : (dInt >= 1000
                            ? (dInt / 1000) + "." + ((dInt % 1000) / 100) + "km"
                            : dInt + "m");
                    cachedCoords = p[0] + " " + p[1] + " " + p[2];
                    distW = tr.getWidth(cachedDist);
                    innerW = Math.max(94, Math.max(tr.getWidth("WP  ") + distW + 8, tr.getWidth(cachedCoords)));
                }
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight * 2 + 9;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, 0xFFFBBF24);
                Gfx.text(c, tr, "WP", cx + 7, y + 4, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, cachedDist, rx - distW, y + 4, dInt < 5 ? 0xFF34D399 : 0xFFFBBF24, cfg.shadow);
                Gfx.text(c, tr, cachedCoords, cx, y + 4 + tr.fontHeight + 2, 0xFFF1F5F9, cfg.shadow);
                return size(totalW, totalH);
            }
        });

        // ---- mechanics ----
        ALL.add(new Module("sprint", "Toggle Sprint", "Lunar-style Toggle Sprint with Sprinting, Flying, and Sneaking state badge.", "Utility", false, true, 4, 304) {
            @Override
            public void tick(MinecraftClient mc) {
                if (!isEnabled() || mc.player == null) return;
                if (mc.options.forwardKey.isPressed() && !mc.player.isSneaking() && !mc.player.horizontalCollision
                        && !mc.player.isUsingItem() && mc.player.getHungerManager().getFoodLevel() > 6) {
                    mc.player.setSprinting(true);
                }
            }

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();

                String state = null;
                int dotCol = cfg.accentColor();
                if (mc.player.getAbilities().flying) {
                    state = "FLYING";
                    dotCol = 0xFF38BDF8;
                } else if (mc.player.isSneaking()) {
                    state = Features.toggleSneakOn ? "SNEAK (LOCKED)" : "SNEAKING";
                    dotCol = 0xFFFBBF24;
                } else if (mc.player.isSprinting()) {
                    state = "SPRINTING";
                    dotCol = 0xFF34D399;
                } else if (editing) {
                    state = "SPRINT READY";
                }
                if (state == null) return size(0, 0);

                int innerW = 8 + tr.getWidth(state);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                Hud.dot(c, cx, y + 6, dotCol);
                Gfx.text(c, tr, state, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                return size(totalW, totalH);
            }
        });

        ALL.add(new Module("invhud", "Inventory HUD", "Transparent 9x3 inventory grid with slot frames, stack overlays, and free slot count.", "HUD", false, true, 4, 200) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                var inv = mc.player.getInventory();
                int empty = 0;
                for (int i = 0; i < 27; i++) {
                    if (inv.getStack(9 + i).isEmpty()) empty++;
                }

                int headerH = tr.fontHeight + 3;
                int w = 9 * 18 + 8;
                int h = headerH + 3 * 18 + 6;
                int gridX = x + 4;
                int gridY = y + headerH + 2;

                // Pass 1: outer frame + all slot cells
                if (cfg.background) {
                    if (cfg.glassHud) {
                        Hud.glassPanel(c, x, y, w, h, 0x48090C12, 0x2AFFFFFF);
                        c.fill(x + 2, y + 1, x + w - 2, y + 2, 0x14FFFFFF);
                    } else {
                        Hud.round(c, x, y, w, h, 0x44000000);
                    }
                    for (int i = 0; i < 27; i++) {
                        int sx = gridX + (i % 9) * 18;
                        int sy = gridY + (i / 9) * 18;
                        Hud.round(c, sx, sy, 17, 17, 0x18FFFFFF);
                    }
                }
                // Pass 2: all item icons together
                for (int i = 0; i < 27; i++) {
                    ItemStack st = inv.getStack(9 + i);
                    if (st.isEmpty()) continue;
                    c.drawItem(st, gridX + (i % 9) * 18, gridY + (i / 9) * 18);
                }
                // Pass 3: stack overlays + header text
                for (int i = 0; i < 27; i++) {
                    ItemStack st = inv.getStack(9 + i);
                    if (st.isEmpty()) continue;
                    Gfx.stackOverlay(c, tr, st, gridX + (i % 9) * 18, gridY + (i / 9) * 18);
                }
                int freeCol = cfg.dynamicColors
                        ? (empty == 0 ? 0xFFFB7185 : empty <= 5 ? 0xFFFBBF24 : 0xFF34D399)
                        : cfg.accentColor();
                Gfx.text(c, tr, "INV", x + 5, y + 3, 0xFF94A3B8, cfg.shadow);
                String freeTxt = empty + " FREE";
                Gfx.text(c, tr, freeTxt, x + w - 5 - tr.getWidth(freeTxt), y + 3, freeCol, cfg.shadow);
                return size(w, h);
            }
        });

        ALL.add(new Module("zoom", "Zoom", "Hold C for smooth frame-interpolated zoom with proportional mouse dampening.", "Visual", true, false, 0, 0) {
            @Override
            public void onToggle(boolean on) {
                Features.zoomEnabled = on;
                if (!on) Features.resetZoom(mc());
            }

            @Override
            public void stop(MinecraftClient mc) {
                Features.resetZoom(mc);
            }
        });

        ALL.add(new Module("freelook", "Free Look", "Orbit camera without turning your player (Left Alt hold or toggle in Settings).", "Visual", true, false, 0, 0) {
            private boolean wasDown;

            @Override
            public void stop(MinecraftClient mc) {
                wasDown = false;
                Features.freeEnd(mc);
            }

            @Override
            public void onToggle(boolean on) {
                if (!on) {
                    wasDown = false;
                    Features.freeEnd(mc());
                }
            }

            @Override
            public void tick(MinecraftClient mc) {
                if (!isEnabled()) {
                    if (Features.freeActive) Features.freeEnd(mc);
                    wasDown = false;
                    return;
                }
                boolean down = mc.currentScreen == null && Features.freeHeld();
                if (Config.get().freelookToggle) {
                    if (down && !wasDown) {
                        if (Features.freeActive) Features.freeEnd(mc);
                        else if (mc.player != null) Features.freeBegin(mc);
                    }
                    wasDown = down;
                } else {
                    wasDown = down;
                    if (down && !Features.freeActive && mc.player != null) {
                        Features.freeBegin(mc);
                    } else if (!down && Features.freeActive) {
                        Features.freeEnd(mc);
                    }
                }
            }
        });

        ALL.add(new Module("togglesneak", "Toggle Sneak", "Tap sneak to latch crouch, with auto flight unlock so flying never plunges.", "Utility", false, false, 0, 0) {
            private Boolean saved;
            private boolean wasFlying;

            @Override
            public void stop(MinecraftClient mc) {
                try {
                    if (saved != null && mc != null && mc.options != null) {
                        Gfx.rawSet(mc.options.getSneakToggled(), saved);
                        mc.options.sneakKey.setPressed(false);
                    }
                } catch (Exception ignored) {
                }
                saved = null;
                wasFlying = false;
            }

            @Override
            public void tick(MinecraftClient mc) {
                if (mc == null || mc.options == null) return;
                try {
                    Object opt = mc.options.getSneakToggled();
                    if (isEnabled()) {
                        if (saved == null) saved = (Boolean) Gfx.rawGet(opt);
                        Gfx.rawSet(opt, Boolean.TRUE);
                        boolean flying = mc.player != null && mc.player.getAbilities().flying;
                        if (Config.get().sneakFlyUnlock && flying && !wasFlying) {
                            mc.options.sneakKey.setPressed(false);
                        }
                        wasFlying = flying;
                    } else if (saved != null) {
                        Gfx.rawSet(opt, saved);
                        mc.options.sneakKey.setPressed(false);
                        saved = null;
                        wasFlying = false;
                    }
                } catch (Exception e) {
                    throw new RuntimeException(e);
                }
            }
        });

        ALL.add(new Module("perspective", "Quick Perspective", "Press V to switch perspectives (optional front view cycle in Settings).", "Utility", true, false, 0, 0) {
            @Override public void tick(MinecraftClient mc) {
                if (!isEnabled() || mc.currentScreen != null || Features.perspectiveKey == null) return;
                while (Features.perspectiveKey.wasPressed()) {
                    var current = mc.options.getPerspective();
                    if (Config.get().perspectiveFront) {
                        mc.options.setPerspective(switch (current) {
                            case FIRST_PERSON -> net.minecraft.client.option.Perspective.THIRD_PERSON_BACK;
                            case THIRD_PERSON_BACK -> net.minecraft.client.option.Perspective.THIRD_PERSON_FRONT;
                            default -> net.minecraft.client.option.Perspective.FIRST_PERSON;
                        });
                    } else {
                        mc.options.setPerspective(current.isFirstPerson()
                            ? net.minecraft.client.option.Perspective.THIRD_PERSON_BACK
                            : net.minecraft.client.option.Perspective.FIRST_PERSON);
                    }
                }
            }
        });

        ALL.add(new Module("crosshair", "Crosshair Editor", "Custom crosshair shapes & colours with dynamic reach & hitmarker indications.", "Visual", false, false, 0, 0) {
        });

        ALL.add(new Module("fullbright", "Fullbright", "Adjustable cave fullbright (4x–16x in Settings) with safe baseline restore.", "Visual", false, false, 0, 0) {
            private Object saved;
            private java.lang.reflect.Field fld;

            private java.lang.reflect.Field field(Object opt) {
                if (fld == null) {
                    for (java.lang.reflect.Field f : opt.getClass().getDeclaredFields()) {
                        if (!java.lang.reflect.Modifier.isStatic(f.getModifiers()) && !java.lang.reflect.Modifier.isFinal(f.getModifiers())
                                && f.getType() == Object.class) {
                            f.setAccessible(true);
                            fld = f;
                            break;
                        }
                    }
                }
                return fld;
            }

            @Override
            public void stop(MinecraftClient mc) {
                try {
                    Object opt = mc.options.getGamma();
                    java.lang.reflect.Field f = field(opt);
                    if (f != null && saved != null) {
                        f.set(opt, saved);
                        saved = null;
                    }
                } catch (Exception ignored) {
                }
            }

            @Override
            public void tick(MinecraftClient mc) {
                try {
                    Object opt = mc.options.getGamma();
                    java.lang.reflect.Field f = field(opt);
                    if (f == null) return;
                    if (isEnabled()) {
                        if (saved == null) {
                            Object cur = f.get(opt);
                            saved = (cur instanceof Double d && d > 2.0) ? Double.valueOf(1.0) : cur;
                        }
                        f.set(opt, (double) Config.get().fullbrightLevel);
                    } else if (saved != null) {
                        f.set(opt, saved);
                        saved = null;
                    }
                } catch (Exception ignored) {
                    // keep the game running
                }
            }
        });

        ALL.add(new Module("compass", "Compass Bar", "Directional compass ribbon with live degrees and Waypoint bearing.", "HUD", false, true, 160, 4) {
            private final String[] dirs = {"N", "NE", "E", "SE", "S", "SW", "W", "NW"};
            private int lastDeg = -1, lastWpDist = -1, prevW, curW, degW, nextW, wpW, innerW = 80;
            private String lastWpArrow = "";
            private String prevS = "NW  ", curS = "N", degS = " 0\u00B0", nextS = "  NE", wpS = "";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return size(0, 0);
                Config cfg = Config.get();
                var tr = Hud.tr();
                float bearing = (((mc.player.getYaw() + 180f) % 360f) + 360f) % 360f;
                int deg = Math.floorMod(Math.round(bearing), 360);
                boolean wpDirty = false;
                if (cfg.waypoint != null) {
                    double dx = cfg.waypoint[0] + 0.5 - mc.player.getX();
                    double dz = cfg.waypoint[2] + 0.5 - mc.player.getZ();
                    int dist = (int) Math.round(Math.hypot(dx, dz));
                    float wpDeg = (float) Math.toDegrees(Math.atan2(dx, -dz));
                    float rel = ((wpDeg - bearing + 540f) % 360f) - 180f;
                    String arrow = Math.abs(rel) <= 22f ? "^" : rel > 22f && rel < 158f ? ">" : rel < -22f && rel > -158f ? "<" : "v";
                    if (dist != lastWpDist || !arrow.equals(lastWpArrow)) {
                        lastWpDist = dist;
                        lastWpArrow = arrow;
                        wpS = "  WP " + arrow + " " + dist + "m";
                        wpW = tr.getWidth(wpS);
                        wpDirty = true;
                    }
                } else if (!wpS.isEmpty()) {
                    lastWpDist = -1;
                    lastWpArrow = "";
                    wpS = "";
                    wpW = 0;
                    wpDirty = true;
                }
                if (deg != lastDeg || wpDirty || degW == 0) {
                    lastDeg = deg;
                    int idx = Math.floorMod((deg + 22) / 45, 8);
                    prevS = dirs[(idx + 7) % 8] + "  ";
                    curS = dirs[idx];
                    nextS = "  " + dirs[(idx + 1) % 8];
                    degS = " " + deg + "\u00B0";
                    prevW = tr.getWidth(prevS);
                    curW = tr.getWidth(curS);
                    degW = tr.getWidth(degS);
                    nextW = tr.getWidth(nextS);
                    innerW = prevW + curW + degW + nextW + wpW + 8;
                }
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int h = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, h);
                int cx = x + inset;
                int py = y + 4;
                Gfx.text(c, tr, prevS, cx, py, 0xFF64748B, cfg.shadow);
                cx += prevW;
                Gfx.text(c, tr, curS, cx, py, cfg.accentColor(), cfg.shadow);
                cx += curW;
                Gfx.text(c, tr, degS, cx, py, 0xFFF8FAFC, cfg.shadow);
                cx += degW;
                Gfx.text(c, tr, nextS, cx, py, 0xFF64748B, cfg.shadow);
                if (!wpS.isEmpty()) {
                    cx += nextW;
                    Gfx.text(c, tr, wpS, cx, py, 0xFF34D399, cfg.shadow);
                }
                return size(totalW, h);
            }
        });

        ALL.add(new Module("entitycount", "Entity & Chunk", "FastClient diagnostic readout showing loaded entities and active render distance.", "HUD", false, true, 4, 154) {
            private long lastCheckMs;
            private int cachedEntities, cachedRd = -1, s1W, s2W;
            private String s1 = "E 0", s2 = "  RD 12";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.world == null || mc.options == null) return size(0, 0);
                var tr = Hud.tr();
                long now = System.currentTimeMillis();
                if (now - lastCheckMs > 300L || s1W == 0) {
                    lastCheckMs = now;
                    int count = 0;
                    for (var ignored : mc.world.getEntities()) count++;
                    Object rdObj = null;
                    try { rdObj = Gfx.rawGet(mc.options.getViewDistance()); } catch (Throwable ignored) {}
                    int rd = rdObj instanceof Integer i ? i : 12;
                    if (count != cachedEntities || s1W == 0) {
                        cachedEntities = count;
                        s1 = "E " + count;
                        s1W = tr.getWidth(s1);
                    }
                    if (rd != cachedRd || s2W == 0) {
                        cachedRd = rd;
                        s2 = "  RD " + rd;
                        s2W = tr.getWidth(s2);
                    }
                }
                Config cfg = Config.get();
                int totalW = Hud.cardInset() + s1W + s2W + Hud.cardPadX();
                int h = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, h);
                int eCol = cfg.dynamicColors && cachedEntities > 150 ? 0xFFFBBF24 : 0xFFF8FAFC;
                Gfx.text(c, tr, s1, x + inset, y + 4, eCol, cfg.shadow);
                Gfx.text(c, tr, s2, x + inset + s1W, y + 4, cfg.accentColor(), cfg.shadow);
                return size(totalW, h);
            }
        });

        ALL.add(new Module("session", "Session Timer", "Live session stopwatch & peak CPS badge inspired by Lunar/LabyMod.", "HUD", false, true, 4, 174) {
            private final long startMs = System.currentTimeMillis();
            private long lastSecs = -1L;
            private int lblW = -1, timeW;
            private String cachedTime = "00:00";

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                Config cfg = Config.get();
                var tr = Hud.tr();
                if (lblW < 0) lblW = tr.getWidth("TIME ");
                long secs = Math.max(0L, (System.currentTimeMillis() - startMs) / 1000L);
                if (secs != lastSecs || timeW == 0) {
                    lastSecs = secs;
                    long hh = secs / 3600L, mm = (secs % 3600L) / 60L, ss = secs % 60L;
                    cachedTime = hh > 0
                            ? String.format("%d:%02d:%02d", hh, mm, ss)
                            : String.format("%02d:%02d", mm, ss);
                    timeW = tr.getWidth(cachedTime);
                }
                int totalW = Hud.cardInset() + lblW + timeW + Hud.cardPadX();
                int h = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, h);
                Gfx.text(c, tr, "TIME ", x + inset, y + 4, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, cachedTime, x + inset + lblW, y + 4, cfg.accentColor(), cfg.shadow);
                return size(totalW, h);
            }
        });

        ALL.add(new Module("nobob", "No View Bobbing", "Keeps your crosshair rock-steady while sprinting (FastClient/Lunar PvP tweak).", "Visual", false, false, 0, 0) {
            private Object saved;

            private void restore(MinecraftClient mc) {
                if (saved == null || mc == null || mc.options == null) return;
                try { Gfx.rawSet(mc.options.getBobView(), saved); } catch (Throwable ignored) {}
                saved = null;
            }

            @Override public void stop(MinecraftClient mc) { restore(mc); }
            @Override public void onToggle(boolean on) { if (!on) restore(mc()); }
            @Override public void tick(MinecraftClient mc) {
                if (mc == null || mc.options == null) return;
                try {
                    var opt = mc.options.getBobView();
                    if (isEnabled()) {
                        if (saved == null) saved = Gfx.rawGet(opt);
                        if (Boolean.TRUE.equals(Gfx.rawGet(opt))) {
                            Gfx.rawSet(opt, Boolean.FALSE);
                        }
                    } else if (saved != null) {
                        restore(mc);
                    }
                } catch (Throwable ignored) {}
            }
        });

        ALL.add(new Module("hurtcam", "No Hurt Camera", "Disables or dials down screen shake when taking damage (0%-100% in Settings).", "Visual", false, false, 0, 0) {
            private Object saved;
            private float lastApplied = -1f;
            private void restore(MinecraftClient mc) {
                if (saved == null || mc == null || mc.options == null) return;
                try { Gfx.rawSet(mc.options.getDamageTiltStrength(), saved); } catch (Throwable ignored) {}
                saved = null;
                lastApplied = -1f;
            }
            @Override public void stop(MinecraftClient mc) { restore(mc); }
            @Override public void onToggle(boolean on) { if (!on) restore(mc()); }
            @Override public void tick(MinecraftClient mc) {
                if (mc == null || mc.options == null) return;
                try {
                    if (isEnabled()) {
                        float target = Config.get().hurtCamIntensity;
                        if (saved == null || Math.abs(target - lastApplied) > 0.005f) {
                            var opt = mc.options.getDamageTiltStrength();
                            if (saved == null) saved = Gfx.rawGet(opt);
                            Gfx.rawSet(opt, saved instanceof Double ? Double.valueOf((double) target) : Float.valueOf(target));
                            lastApplied = target;
                        }
                    } else if (saved != null) restore(mc);
                } catch (Throwable ignored) { }
            }
        });

        ALL.add(new Module("timechanger", "Time Changer", "Visually sets time of day (Day, Dawn, Sunset, Midnight, or Cycle) without touching Day Counter.", "Visual", false, false, 0, 0) {
            @Override
            public void onToggle(boolean on) {
                if (on && Config.get().timeMode == 0) Config.get().timeMode = 1;
            }
        });

        ALL.add(new Module("weatherchanger", "Weather Changer", "Visually overrides local sky weather (Clear, Light Rain, Storm, or Thunder).", "Visual", false, false, 0, 0) {
            @Override
            public void onToggle(boolean on) {
                if (on && Config.get().weatherMode == 0) Config.get().weatherMode = 1;
            }
        });

        ALL.add(new Module("lowfire", "Low Fire", "Lowers and scales first-person fire, and auto-hides it with Fire Resistance.", "Visual", true, false, 0, 0) {});

        ALL.add(new Module("lowshield", "Low Shield", "Lowers and trims held shields for cleaner combat sightlines.", "Visual", true, false, 0, 0) {});

        ALL.add(new Module("scoreboardtweaks", "Scoreboard Tweaks", "Hides red sidebar numbers, scales, shifts Y offset, or hides the scoreboard.", "Visual", false, false, 0, 0) {
            @Override
            public void tick(MinecraftClient mc) {
                try {
                    Compat.applyScoreboardNumbers(mc, isEnabled() && Config.get().hideScoreNumbers);
                } catch (Throwable ignored) {}
            }

            @Override
            public void onToggle(boolean on) {
                try {
                    Compat.applyScoreboardNumbers(mc(), on && Config.get().hideScoreNumbers);
                } catch (Throwable ignored) {}
            }
        });

        ALL.add(new Module("bossbartweaks", "Bossbar Tweaks", "Rescales, repositions, or hides server bossbars cleanly (Settings).", "Visual", false, false, 0, 0) {
        });

        ALL.add(new Module("shulkerpreview", "Shulker Preview", "Shows a 9x3 grid preview when hovering a Shulker Box in inventories.", "Utility", true, false, 0, 0) {});

        ALL.add(new ActionModule("copycoords", "Copy Coords", "Copies your current XYZ coordinates & dimension (plus Nether/Overworld match).", "Utility", mc -> {
            if (mc == null || mc.player == null) return "Join a world first to copy your coordinates.";
            String dim = mc.world != null ? mc.world.getRegistryKey().getValue().getPath() : "world";
            int bx = mc.player.getBlockX(), by = mc.player.getBlockY(), bz = mc.player.getBlockZ();
            String coords = bx + ", " + by + ", " + bz + " (" + dim + ")";
            mc.keyboard.setClipboard(coords);
            String portal = "";
            if ("overworld".equals(dim)) portal = " | Nether: " + Math.floorDiv(bx, 8) + ", " + Math.floorDiv(bz, 8);
            else if ("the_nether".equals(dim)) portal = " | Overworld: " + (bx * 8) + ", " + (bz * 8);
            return "Copied: " + coords + portal;
        }));

        Features.sync();
    }

    public static void applyProfile(String id, MinecraftClient mc) {
        Config cfg = Config.get();
        if ("pvp".equals(id)) {
            setGroup(true, "fps", "cps", "keys", "armor", "effects", "targethealth", "combo", "tnttimer",
                    "zoom", "freelook", "sprint", "lowfire", "lowshield", "scoreboardtweaks", "hurtcam", "nobob", "timechanger", "compass");
            setGroup(false, "coords", "biome", "light", "day", "clock", "memory", "invhud", "packdisplay", "saturation", "bossbartweaks", "entitycount");
            cfg.timeMode = 1;
            cfg.hideScoreNumbers = true;
            cfg.hideScoreboard = false;
            Chat.info("Applied PvP Minimal profile.");
        } else if ("smp".equals(id)) {
            setGroup(true, "fps", "coords", "ping", "armor", "effects", "direction", "biome", "compass", "session",
                    "shulkerpreview", "zoom", "freelook", "fullbright", "sprint", "waypoint", "lowfire", "lowshield");
            setGroup(false, "timechanger", "weatherchanger", "tnttimer", "combo", "bossbartweaks", "nobob");
            cfg.timeMode = 0;
            cfg.weatherMode = 0;
            cfg.hideScoreboard = false;
            cfg.hideBossbar = false;
            Chat.info("Applied SMP Clean profile.");
        }
        Features.sync();
        Config.save();
    }

    private static void setGroup(boolean enabled, String... ids) {
        java.util.Set<String> targets = java.util.Set.of(ids);
        for (Module m : ALL) {
            if (!(m instanceof ActionModule) && targets.contains(m.id)) {
                m.setEnabled(enabled);
            }
        }
    }

    static String roman(int n) {
        String[] r = {"", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"};
        return n >= 1 && n <= 10 ? r[n] : String.valueOf(n);
    }
}
