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
            if (mc.player == null) return new int[]{0, 0};
            List<String> l = lines(mc);
            if (l == null || l.isEmpty()) {
                if (!editing) return new int[]{0, 0};
                l = List.of(name);
            }
            return Hud.textBox(c, x, y, l);
        }
    }

    public static void init() {
        if (!ALL.isEmpty()) return;

        ALL.add(new Module("fps", "FPS", "Zero-overhead live FPS with color coding, 1% low, and mini frame sparkline.", "HUD", true, true, 4, 4) {
            private int lastFps = -1, lastSubVal = -1;
            private String cachedNum = "0", cachedSub = "1% 0";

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

                String num = cachedNum;
                String unit = " FPS";
                int textW = 8 + tr.getWidth(num) + tr.getWidth(unit);

                if (!cfg.fpsSparkline) {
                    int h = tr.fontHeight + 7;
                    int totalW = Hud.cardInset() + textW + Hud.cardPadX();
                    int inset = Hud.cardFrame(c, x, y, totalW, h);
                    int cy = y + 4;
                    Hud.dot(c, x + inset, cy + 2, fpsCol);
                    Gfx.text(c, tr, num, x + inset + 8, cy, fpsCol, cfg.shadow);
                    Gfx.text(c, tr, unit, x + inset + 8 + tr.getWidth(num), cy, 0xFF94A3B8, cfg.shadow);
                    return new int[]{totalW, h};
                }

                int low = FpsMetrics.onePercentLow();
                int subKey = low > 0 ? low : -(FpsMetrics.averageFps() > 0 ? FpsMetrics.averageFps() : fps);
                if (subKey != lastSubVal) {
                    lastSubVal = subKey;
                    cachedSub = low > 0 ? "1% " + low : "AVG " + (-subKey);
                }
                String sub = cachedSub;
                int leftColW = Math.max(textW, tr.getWidth(sub));
                int bars = FpsMetrics.historyCapacity();
                int graphW = bars * 2 - 1; // 39px
                int h = tr.fontHeight * 2 + 8;
                int totalW = Hud.cardInset() + leftColW + 8 + graphW + Hud.cardPadX();
                int inset = Hud.cardFrame(c, x, y, totalW, h);
                int cx = x + inset;

                // Primary FPS line + 1% low readout
                Hud.dot(c, cx, y + 5, fpsCol);
                Gfx.text(c, tr, num, cx + 8, y + 3, fpsCol, cfg.shadow);
                Gfx.text(c, tr, unit, cx + 8 + tr.getWidth(num), y + 3, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, sub, cx, y + 4 + tr.fontHeight + 1, 0xFF64748B, cfg.shadow);

                // Subtle vertical separator
                int divX = cx + leftColW + 4;
                c.fill(divX, y + 4, divX + 1, y + h - 4, 0x22FFFFFF);

                // 20-bar mini FPS history sparkline
                int gx = divX + 4;
                int gyTop = y + 4;
                int gh = h - 8;
                c.fill(gx, gyTop + gh - 1, gx + graphW, gyTop + gh, 0x1EFFFFFF);
                int count = FpsMetrics.historyCount();
                int maxFps = Math.max(60, FpsMetrics.historyMax());
                int offset = bars - count;
                for (int i = 0; i < bars; i++) {
                    int bx = gx + i * 2;
                    if (i < offset) {
                        c.fill(bx, gyTop + gh - 2, bx + 1, gyTop + gh - 1, 0x3364748B);
                    } else {
                        int v = FpsMetrics.historyAt(i - offset);
                        int barH = Math.max(2, Math.min(gh - 1, Math.round((v / (float) maxFps) * (gh - 1))));
                        int barCol = cfg.dynamicColors
                                ? Hud.tierColor(v >= 60 ? 1.0 : v >= 30 ? 0.5 : 0.1)
                                : cfg.accentColor();
                        c.fill(bx, gyTop + gh - 1 - barH, bx + 1, gyTop + gh - 1, barCol);
                    }
                }
                return new int[]{totalW, h};
            }
        });

        ALL.add(new Module("coords", "Coordinates", "Color-coded XYZ, facing cardinal badge, and Nether/Overworld portal conversion.", "HUD", false, true, 4, 26) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();

                int bx = mc.player.getBlockX(), by = mc.player.getBlockY(), bz = mc.player.getBlockZ();
                Direction dir = mc.player.getHorizontalFacing();
                String facing = switch (dir) {
                    case NORTH -> "N -Z";
                    case SOUTH -> "S +Z";
                    case EAST -> "E +X";
                    case WEST -> "W -X";
                    default -> "";
                };

                String dim = mc.world != null ? mc.world.getRegistryKey().getValue().getPath() : "overworld";
                String portalLine = null;
                int portalCol = 0xFF94A3B8;
                if (cfg.coordsPortal) {
                    if ("overworld".equals(dim)) {
                        portalLine = "NETHER  " + Math.floorDiv(bx, 8) + " / " + Math.floorDiv(bz, 8);
                        portalCol = 0xFFF59E0B;
                    } else if ("the_nether".equals(dim)) {
                        portalLine = "OVERWORLD  " + (bx * 8) + " / " + (bz * 8);
                        portalCol = 0xFF34D399;
                    }
                }

                String sx = String.valueOf(bx), sy = String.valueOf(by), sz = String.valueOf(bz);
                int row1W = tr.getWidth("X ") + tr.getWidth(sx) + tr.getWidth("  Y ") + tr.getWidth(sy)
                        + tr.getWidth("  Z ") + tr.getWidth(sz) + 10 + tr.getWidth(facing);
                int innerW = portalLine != null ? Math.max(row1W, tr.getWidth(portalLine)) : row1W;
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
                cx += tr.getWidth("X ");
                Gfx.text(c, tr, sx, cx, py, 0xFFF1F5F9, cfg.shadow);
                cx += tr.getWidth(sx);

                Gfx.text(c, tr, "  Y ", cx, py, yCol, cfg.shadow);
                cx += tr.getWidth("  Y ");
                Gfx.text(c, tr, sy, cx, py, 0xFFF1F5F9, cfg.shadow);
                cx += tr.getWidth(sy);

                Gfx.text(c, tr, "  Z ", cx, py, zCol, cfg.shadow);
                cx += tr.getWidth("  Z ");
                Gfx.text(c, tr, sz, cx, py, 0xFFF1F5F9, cfg.shadow);

                Gfx.text(c, tr, facing, rx - tr.getWidth(facing), py, cfg.accentColor(), cfg.shadow);

                if (portalLine != null) {
                    Gfx.text(c, tr, portalLine, x + inset, y + 4 + tr.fontHeight + 2, portalCol, cfg.shadow);
                }
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("cps", "CPS", "Dual LMB/RMB click tracker with click flash, activity meters, and peak CPS.", "HUD", true, true, 4, 34) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                Config cfg = Config.get();
                var tr = Hud.tr();
                int l = Tracker.left(), r = Tracker.right();
                float lp = cfg.cpsPeak ? Tracker.leftPulse() : (Tracker.leftDown() ? 1f : 0f);
                float rp = cfg.cpsPeak ? Tracker.rightPulse() : (Tracker.rightDown() ? 1f : 0f);
                int accent = cfg.accentColor();

                String lVal = String.valueOf(l), rVal = String.valueOf(r);
                String lTag = "LMB ", rTag = " RMB";
                int leftW = Math.max(38, tr.getWidth(lTag) + tr.getWidth(lVal) + 8);
                int rightW = Math.max(38, tr.getWidth(rVal) + tr.getWidth(rTag) + 8);
                int midGap = 7;

                boolean showPeak = cfg.cpsPeak;
                int h = showPeak ? tr.fontHeight * 2 + 8 : tr.fontHeight + 9;
                int totalW = Hud.cardInset() + leftW + midGap + rightW + Hud.cardPadX();
                int inset = Hud.cardFrame(c, x, y, totalW, h);

                int lx = x + inset;
                int rx = lx + leftW + midGap;
                int zoneH = tr.fontHeight + 4;

                // Interactive flash zone backgrounds
                if (lp > 0.02f) {
                    Hud.round(c, lx, y + 3, leftW, zoneH, Hud.withAlpha(accent, Math.round(lp * 85)));
                }
                if (rp > 0.02f) {
                    Hud.round(c, rx, y + 3, rightW, zoneH, Hud.withAlpha(accent, Math.round(rp * 85)));
                }

                // Divider
                int divX = lx + leftW + midGap / 2;
                c.fill(divX, y + 4, divX + 1, y + 3 + zoneH - 1, 0x26FFFFFF);

                int lNumCol = cfg.dynamicColors && l >= 12 ? accent : Hud.lerpColor(0xFFF1F5F9, 0xFFFFFFFF, lp);
                int rNumCol = cfg.dynamicColors && r >= 12 ? accent : Hud.lerpColor(0xFFF1F5F9, 0xFFFFFFFF, rp);

                int lTextX = lx + (leftW - (tr.getWidth(lTag) + tr.getWidth(lVal))) / 2;
                Gfx.text(c, tr, lTag, lTextX, y + 5, Hud.lerpColor(0xFF94A3B8, 0xFFF1F5F9, lp), cfg.shadow);
                Gfx.text(c, tr, lVal, lTextX + tr.getWidth(lTag), y + 5, lNumCol, cfg.shadow);

                int rTextX = rx + (rightW - (tr.getWidth(rVal) + tr.getWidth(rTag))) / 2;
                Gfx.text(c, tr, rVal, rTextX, y + 5, rNumCol, cfg.shadow);
                Gfx.text(c, tr, rTag, rTextX + tr.getWidth(rVal), y + 5, Hud.lerpColor(0xFF94A3B8, 0xFFF1F5F9, rp), cfg.shadow);

                if (showPeak) {
                    // Slim dual CPS activity meters + Peak readout
                    int barY = y + 3 + zoneH + 2;
                    c.fill(lx, barY, lx + leftW, barY + 1, 0x22FFFFFF);
                    c.fill(rx, barY, rx + rightW, barY + 1, 0x22FFFFFF);
                    int lFill = Math.min(leftW, Math.round((l / 18f) * leftW));
                    int rFill = Math.min(rightW, Math.round((r / 18f) * rightW));
                    if (lFill > 0) c.fill(lx, barY, lx + lFill, barY + 1, accent);
                    if (rFill > 0) c.fill(rx + rightW - rFill, barY, rx + rightW, barY + 1, accent);
                    String pk = "PEAK " + Tracker.peakLeft() + " | " + Tracker.peakRight();
                    Gfx.text(c, tr, pk, lx + (leftW + midGap + rightW - tr.getWidth(pk)) / 2, barY + 2, 0xFF64748B, cfg.shadow);
                }
                return new int[]{totalW, h};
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
                    if (!editing) return new int[]{0, 0};
                    preview = true;
                    n = 3;
                }
                int best = preview ? 7 : Math.max(n, Tracker.bestCombo());
                float remain = preview ? 0.68f : Tracker.comboRemaining();
                float pulse = preview ? 0f : Tracker.attackPulse();

                String num = n + "x";
                String tag = " COMBO";
                String bestStr = "BEST " + best;
                int innerW = Math.max(94, tr.getWidth(num + tag) + 10 + tr.getWidth(bestStr));
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 12;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                int baseCol = cfg.dynamicColors
                        ? (n >= 8 ? cfg.accentColor() : n >= 4 ? 0xFFFBBF24 : 0xFF34D399)
                        : cfg.accentColor();
                int numCol = Hud.lerpColor(baseCol, 0xFFFFFFFF, pulse);

                Gfx.text(c, tr, num, cx, y + 4, numCol, cfg.shadow);
                Gfx.text(c, tr, tag, cx + tr.getWidth(num), y + 4, 0xFFCBD5E1, cfg.shadow);
                Gfx.text(c, tr, bestStr, rx - tr.getWidth(bestStr), y + 4, 0xFF64748B, cfg.shadow);

                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 2, 0x22FFFFFF);
                int fw = Math.max(2, Math.round(innerW * remain));
                c.fill(cx, barY, cx + fw, barY + 2, baseCol);

                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("keys", "Keystrokes", "Smooth animated WASD, bound key labels, two-line CPS buttons, and glowing spacebar.", "HUD", true, true, 4, 66) {
            private final float[] anim = new float[7];
            private long lastNs;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return new int[]{0, 0};
                Config cfg = Config.get();
                long now = System.nanoTime();
                float dt = lastNs == 0 ? 0.016f : Math.min(0.1f, (now - lastNs) / 1_000_000_000f);
                lastNs = now;

                boolean[] pressed = {
                    mc.options.forwardKey.isPressed(),
                    mc.options.leftKey.isPressed(),
                    mc.options.backKey.isPressed(),
                    mc.options.rightKey.isPressed(),
                    Tracker.leftDown(),
                    Tracker.rightDown(),
                    mc.options.jumpKey.isPressed()
                };
                for (int i = 0; i < anim.length; i++) {
                    float target = pressed[i] ? 1f : 0f;
                    if (!cfg.smoothKeystrokes) {
                        anim[i] = target;
                    } else {
                        float speed = pressed[i] ? 22f : 11f;
                        float step = Math.min(1f, dt * speed);
                        anim[i] += (target - anim[i]) * step;
                        if (Math.abs(target - anim[i]) < 0.01f) anim[i] = target;
                    }
                }

                int s = 22, g = 2, totalW = 3 * s + 2 * g; // 70px
                int mh = 22, hw = (totalW - g) / 2;         // 34px
                int sh = 13;

                drawKey(c, x + s + g, y, s, s, keyLabel(mc.options.forwardKey, "W"), anim[0]);
                drawKey(c, x, y + s + g, s, s, keyLabel(mc.options.leftKey, "A"), anim[1]);
                drawKey(c, x + s + g, y + s + g, s, s, keyLabel(mc.options.backKey, "S"), anim[2]);
                drawKey(c, x + 2 * (s + g), y + s + g, s, s, keyLabel(mc.options.rightKey, "D"), anim[3]);

                drawMouse(c, x, y + 2 * (s + g), hw, mh, "LMB", Tracker.left(), Math.max(anim[4], Tracker.leftPulse() * 0.75f));
                drawMouse(c, x + hw + g, y + 2 * (s + g), hw, mh, "RMB", Tracker.right(), Math.max(anim[5], Tracker.rightPulse() * 0.75f));

                // Spacebar with expanding glowing center line
                int spY = y + 2 * (s + g) + mh + g;
                drawKeyFrame(c, x, spY, totalW, sh, anim[6]);
                int barW = 24 + Math.round(anim[6] * 18);
                int barX = x + (totalW - barW) / 2;
                int barY = spY + sh / 2 - 1;
                int barCol = Hud.lerpColor(0xFF94A3B8, 0xFFFFFFFF, anim[6]);
                Hud.round(c, barX, barY, barW, 2, barCol);

                return new int[]{totalW, 2 * (s + g) + mh + g + sh};
            }

            private String keyLabel(KeyBinding k, String fallback) {
                try {
                    String s = k.getBoundKeyLocalizedText().getString().trim();
                    if (s.isEmpty()) return fallback;
                    if (s.length() <= 3) return s.toUpperCase(java.util.Locale.ROOT);
                    return s.substring(0, 2).toUpperCase(java.util.Locale.ROOT);
                } catch (Throwable t) {
                    return fallback;
                }
            }

            private void drawKeyFrame(DrawContext c, int x, int y, int w, int h, float t) {
                Config cfg = Config.get();
                int accent = cfg.accentColor();
                if (cfg.glassHud) {
                    int idleBg = cfg.background ? 0x48090C12 : 0x18090C12;
                    int fill = Hud.lerpColor(idleBg, cfg.accentWithAlpha(0xA8), t);
                    int border = Hud.lerpColor(0x2AFFFFFF, accent, t);
                    Hud.glassPanel(c, x, y, w, h, fill, border);
                    int topAlpha = Math.round(0x16 * (1f - t * 0.4f));
                    c.fill(x + 2, y + 1, x + w - 2, y + 2, (topAlpha << 24) | 0x00FFFFFF);
                } else {
                    int idleBg = cfg.background ? 0x44000000 : 0x18000000;
                    int fill = Hud.lerpColor(idleBg, Hud.withAlpha(accent, 0xA8), t);
                    Hud.round(c, x, y, w, h, fill);
                }
            }

            private void drawKey(DrawContext c, int x, int y, int w, int h, String label, float t) {
                drawKeyFrame(c, x, y, w, h, t);
                var tr = Hud.tr();
                int tw = tr.getWidth(label);
                int textCol = Hud.lerpColor(0xFFCBD5E1, 0xFFFFFFFF, t);
                Gfx.text(c, tr, label, x + (w - tw) / 2, y + (h - tr.fontHeight) / 2 + 1, textCol, Config.get().shadow);
            }

            private void drawMouse(DrawContext c, int x, int y, int w, int h, String label, int cps, float t) {
                drawKeyFrame(c, x, y, w, h, t);
                var tr = Hud.tr();
                int lblCol = Hud.lerpColor(0xFFF1F5F9, 0xFFFFFFFF, t);
                int subCol = Hud.lerpColor(0xFF94A3B8, 0xFFF8FAFC, t);
                Gfx.text(c, tr, label, x + (w - tr.getWidth(label)) / 2, y + 3, lblCol, Config.get().shadow);
                String sub = cps + " CPS";
                Gfx.text(c, tr, sub, x + (w - tr.getWidth(sub)) / 2, y + 12, subCol, Config.get().shadow);
                if (t > 0.05f) {
                    int lineW = Math.round((w - 6) * t);
                    int lx = x + (w - lineW) / 2;
                    c.fill(lx, y + h - 2, lx + lineW, y + h - 1, Hud.lerpColor(Config.get().accentColor(), 0xFFFFFFFF, t * 0.5f));
                }
            }
        });

        ALL.add(new Module("ping", "Ping", "Signal-strength bars and color-coded server latency in ms.", "HUD", false, true, 4, 150) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                Config cfg = Config.get();
                var tr = Hud.tr();
                boolean local = mc.isInSingleplayer();
                int ms = 0;
                if (!local) {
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

                int bars = local ? 4 : (ms <= 0 ? 1 : ms < 80 ? 4 : ms < 150 ? 3 : ms < 260 ? 2 : 1);
                int sigCol = cfg.dynamicColors
                        ? (local || ms < 80 ? 0xFF34D399 : ms < 150 ? 0xFFA3E635 : ms < 260 ? 0xFFFBBF24 : 0xFFFB7185)
                        : cfg.accentColor();

                String val = local ? "LOCAL" : (ms > 0 ? String.valueOf(ms) : "...");
                String unit = local ? "" : " ms";
                int signalW = 11; // 4 bars x 2px + 1px gap
                int innerW = signalW + 5 + tr.getWidth(val) + tr.getWidth(unit);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int h = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, h);
                int cx = x + inset;

                // 4-bar rising signal strength meter
                int baseY = y + h - 4;
                for (int i = 0; i < 4; i++) {
                    int bh = 3 + i * 2;
                    int bx = cx + i * 3;
                    int col = i < bars ? sigCol : 0x2AFFFFFF;
                    c.fill(bx, baseY - bh, bx + 2, baseY, col);
                }

                int tx = cx + signalW + 5;
                Gfx.text(c, tr, val, tx, y + 4, local ? sigCol : (cfg.dynamicColors ? sigCol : 0xFFF1F5F9), cfg.shadow);
                if (!unit.isEmpty()) {
                    Gfx.text(c, tr, unit, tx + tr.getWidth(val), y + 4, 0xFF94A3B8, cfg.shadow);
                }
                return new int[]{totalW, h};
            }
        });

        ALL.add(new Module("armor", "Armor Status", "Obsidian Glass durability bars, percentage/points toggle, offhand tracking, and low warnings.", "HUD", true, true, 4, 172) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();
                EquipmentSlot[] slots = {
                    EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS,
                    EquipmentSlot.FEET, EquipmentSlot.MAINHAND, EquipmentSlot.OFFHAND
                };
                List<ItemStack> items = new ArrayList<>();
                List<String> labels = new ArrayList<>();
                List<Double> ratios = new ArrayList<>();
                int maxLabelW = 30;
                for (EquipmentSlot sl : slots) {
                    ItemStack st = mc.player.getEquippedStack(sl);
                    if (st.isEmpty()) continue;
                    items.add(st);
                    if (st.isDamageable()) {
                        int max = Math.max(1, st.getMaxDamage());
                        int rem = Math.max(0, max - st.getDamage());
                        double r = rem / (double) max;
                        String lbl = cfg.armorPercent ? (Math.round(r * 100) + "%") : String.valueOf(rem);
                        labels.add(lbl);
                        ratios.add(r);
                        maxLabelW = Math.max(maxLabelW, tr.getWidth(lbl));
                    } else {
                        String lbl = st.getCount() > 1 ? "x" + st.getCount() : "x1";
                        labels.add(lbl);
                        ratios.add(-1.0);
                        maxLabelW = Math.max(maxLabelW, tr.getWidth(lbl));
                    }
                }
                if (items.isEmpty()) {
                    if (!editing) return new int[]{0, 0};
                    return Hud.oneLine(c, x, y, "Armor Status");
                }

                int barW = Math.max(32, maxLabelW + 2);
                int totalW = Hud.cardInset() + 19 + barW + Hud.cardPadX();
                int totalH = items.size() * 17 + 5;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int pulseAlpha = 28 + (int) (Math.abs(Math.sin(System.currentTimeMillis() / 220.0)) * 45);

                for (int i = 0; i < items.size(); i++) {
                    ItemStack st = items.get(i);
                    String lbl = labels.get(i);
                    double r = ratios.get(i);
                    int ry = y + 3 + i * 17;

                    if (r >= 0 && r < 0.15) {
                        Hud.round(c, cx - 1, ry, 19 + barW + 1, 16, Hud.withAlpha(0xFFFB7185, pulseAlpha));
                    }
                    c.drawItem(st, cx, ry);
                    if (r >= 0) {
                        int col = cfg.dynamicColors
                                ? Hud.tierColor(r >= 0.50 ? 1.0 : r >= 0.20 ? 0.5 : 0.1)
                                : 0xFFF1F5F9;
                        Gfx.text(c, tr, lbl, cx + 19, ry + 2, col, cfg.shadow);
                        int trackY = ry + 12;
                        c.fill(cx + 19, trackY, cx + 19 + barW, trackY + 2, 0x26FFFFFF);
                        int fillW = Math.max(2, (int) Math.round(r * barW));
                        c.fill(cx + 19, trackY, cx + 19 + fillW, trackY + 2, col);
                    } else {
                        Gfx.text(c, tr, lbl, cx + 19, ry + 4, 0xFFCBD5E1, cfg.shadow);
                    }
                }
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("effects", "Potion Effects", "Color-coded potion badges, right-aligned timers, and live duration bars.", "HUD", true, true, 4, 260) {
            private final java.util.Map<String, Integer> maxDur = new java.util.HashMap<>();

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();

                List<String> names = new ArrayList<>();
                List<String> times = new ArrayList<>();
                List<Integer> colors = new ArrayList<>();
                List<Boolean> helpful = new ArrayList<>();
                List<Float> progress = new ArrayList<>();
                List<Boolean> urgent = new ArrayList<>();

                for (StatusEffectInstance e : mc.player.getStatusEffects()) {
                    String n = Compat.effectName(e);
                    int amp = e.getAmplifier() + 1;
                    String fullName = n + (amp > 1 ? " " + roman(amp) : "");
                    int dur = e.getDuration();
                    String time = dur < 0 ? "inf" : String.format("%d:%02d", dur / 1200, (dur / 20) % 60);
                    float pct = 1f;
                    if (dur >= 0) {
                        String key = n + ":" + amp;
                        int prevMax = maxDur.getOrDefault(key, dur);
                        if (dur > prevMax) prevMax = dur;
                        maxDur.put(key, Math.max(20, prevMax));
                        pct = Math.max(0f, Math.min(1f, dur / (float) Math.max(20, prevMax)));
                    }
                    names.add(fullName);
                    times.add(time);
                    colors.add(Compat.effectColor(e));
                    helpful.add(Compat.effectHelpful(e));
                    progress.add(pct);
                    urgent.add(dur >= 0 && dur < 200);
                }

                if (names.isEmpty()) {
                    if (!editing) return new int[]{0, 0};
                    names.add("Speed II"); times.add("1:45"); colors.add(0xFF38BDF8); helpful.add(true); progress.add(0.75f); urgent.add(false);
                    names.add("Fire Resistance"); times.add("2:30"); colors.add(0xFFFF7A45); helpful.add(true); progress.add(0.48f); urgent.add(false);
                }

                int maxNameW = 0, maxTimeW = 0;
                for (int i = 0; i < names.size(); i++) {
                    maxNameW = Math.max(maxNameW, tr.getWidth(names.get(i)));
                    maxTimeW = Math.max(maxTimeW, tr.getWidth(times.get(i)));
                }
                int innerW = Math.max(102, 12 + maxNameW + 10 + maxTimeW);
                int rowH = cfg.potionBars ? 16 : 12;
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = 5 + names.size() * rowH;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                boolean flash = (System.currentTimeMillis() / 350) % 2 == 0;

                for (int i = 0; i < names.size(); i++) {
                    int ry = y + 3 + i * rowH;
                    int pCol = colors.get(i);
                    boolean good = helpful.get(i);
                    Hud.glassPanel(c, cx, ry + 1, 8, 8, Hud.withAlpha(pCol, 0xCC), good ? pCol : 0xFFFB7185);
                    c.fill(cx + 2, ry + 3, cx + 4, ry + 5, 0xCCFFFFFF);

                    int nameCol = good ? 0xFFF1F5F9 : 0xFFFDA4AF;
                    Gfx.text(c, tr, names.get(i), cx + 12, ry + 1, nameCol, cfg.shadow);

                    String tm = times.get(i);
                    int tmCol = urgent.get(i) ? (flash ? 0xFFFB7185 : 0xFFFCA5A5) : 0xFFCBD5E1;
                    Gfx.text(c, tr, tm, cx + innerW - tr.getWidth(tm), ry + 1, tmCol, cfg.shadow);

                    if (cfg.potionBars) {
                        int by = ry + 11;
                        c.fill(cx, by, cx + innerW, by + 2, 0x22FFFFFF);
                        int fw = Math.max(2, Math.round(innerW * progress.get(i)));
                        c.fill(cx, by, cx + fw, by + 2, Hud.withAlpha(pCol, 0xEA));
                    }
                }
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("memory", "Memory", "Live JVM heap bar, allocated vs. used MB, color pressure tiers, and GC flash.", "HUD", true, true, 4, 120) {
            private long lastUsedMb;
            private long gcFlashUntil;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                Config cfg = Config.get();
                var tr = Hud.tr();
                Runtime r = Runtime.getRuntime();
                long totalMb = Math.max(1L, r.totalMemory() >> 20);
                long usedMb = Math.max(0L, (r.totalMemory() - r.freeMemory()) >> 20);
                long maxMb = Math.max(1L, r.maxMemory() >> 20);
                if (lastUsedMb - usedMb > 48L) {
                    gcFlashUntil = System.currentTimeMillis() + 900L;
                }
                lastUsedMb = usedMb;

                int pct = (int) Math.min(100L, (usedMb * 100L) / maxMb);
                int memCol = cfg.dynamicColors
                        ? Hud.tierColor(pct < 65 ? 1.0 : pct < 82 ? 0.5 : 0.1)
                        : cfg.accentColor();

                String head = "MEM ";
                String pctStr = pct + "%";
                String detail = usedMb + "/" + maxMb + " MB";
                int innerW = Math.max(106, tr.getWidth(head + pctStr + "   " + detail));
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 13;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Gfx.text(c, tr, head, cx, y + 4, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, pctStr, cx + tr.getWidth(head), y + 4, memCol, cfg.shadow);
                if (System.currentTimeMillis() < gcFlashUntil) {
                    int gx = cx + tr.getWidth(head + pctStr) + 4;
                    Hud.dot(c, gx, y + 6, 0xFF38BDF8);
                }
                Gfx.text(c, tr, detail, rx - tr.getWidth(detail), y + 4, 0xFFCBD5E1, cfg.shadow);

                // Dual-layer heap bar (outer max track, pale committed heap, live used fill)
                int barY = y + tr.fontHeight + 6;
                int barH = 4;
                Hud.round(c, cx, barY, innerW, barH, 0x24FFFFFF);
                int allocW = Math.max(2, Math.min(innerW, (int) Math.round((totalMb / (double) maxMb) * innerW)));
                Hud.round(c, cx, barY, allocW, barH, 0x3694A3B8);
                int usedW = Math.max(2, Math.min(innerW, (int) Math.round((usedMb / (double) maxMb) * innerW)));
                Hud.round(c, cx, barY, usedW, barH, memCol);

                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("clock", "Clock", "12h/24h real-time clock with ticking indicator dot and day tag.", "HUD", false, true, 4, 198) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                Config cfg = Config.get();
                var tr = Hud.tr();
                LocalTime now = LocalTime.now();
                String time = now.format(DateTimeFormatter.ofPattern(cfg.clock24h ? "HH:mm:ss" : "hh:mm:ss"));
                String tag = cfg.clock24h ? "24H" : (now.getHour() < 12 ? "AM" : "PM");
                boolean tickOn = (now.getSecond() % 2) == 0;

                int innerW = 8 + tr.getWidth(time) + 8 + tr.getWidth(tag);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, tickOn ? cfg.accentColor() : 0x4494A3B8);
                Gfx.text(c, tr, time, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, tag, rx - tr.getWidth(tag), y + 4, cfg.accentColor(), cfg.shadow);
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("direction", "Direction", "Scrolling Lunar-style compass strip with degrees, ticks, and waypoint bearing.", "HUD", false, true, 4, 220) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();

                float bearing = (((mc.player.getYaw() + 180f) % 360f) + 360f) % 360f;
                int degInt = Math.floorMod(Math.round(bearing), 360);
                String[] dirs = {"N", "NE", "E", "SE", "S", "SW", "W", "NW"};
                String dirTag = dirs[Math.floorMod((degInt + 22) / 45, 8)];
                String header = degInt + "° " + dirTag;

                int totalW = 158;
                int totalH = 24;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int tapeLeft = x + inset;
                int tapeRight = x + totalW - Hud.cardPadX();
                int midX = (tapeLeft + tapeRight) / 2;

                // Top header readout + center pointer tick
                Gfx.text(c, tr, header, midX - tr.getWidth(header) / 2, y + 2, cfg.accentColor(), cfg.shadow);
                c.fill(midX, y + 11, midX + 1, y + 14, cfg.accentColor());

                // Scrolling 15° tick marks and cardinal markers
                float pxPerDeg = 1.15f;
                int stripY = y + 14;
                c.fill(tapeLeft, stripY + 8, tapeRight, stripY + 9, 0x1AFFFFFF);

                for (int d = 0; d < 360; d += 15) {
                    float diff = ((d - bearing + 540f) % 360f) - 180f;
                    int px = Math.round(midX + diff * pxPerDeg);
                    if (px < tapeLeft + 3 || px > tapeRight - 3) continue;

                    if (d % 45 == 0) {
                        String lbl = dirs[d / 45];
                        boolean major = (d % 90 == 0);
                        int lx = px - tr.getWidth(lbl) / 2;
                        if (lx >= tapeLeft && lx + tr.getWidth(lbl) <= tapeRight) {
                            int col = major ? 0xFFF1F5F9 : 0xFF94A3B8;
                            Gfx.text(c, tr, lbl, lx, stripY, col, cfg.shadow);
                        }
                    } else {
                        c.fill(px, stripY + 4, px + 1, stripY + 8, 0x44CBD5E1);
                    }
                }

                // Waypoint bearing pip if a waypoint is set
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

                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("day", "Day Counter", "World day counter with in-game clock, sun/moon indicator, and day-night cycle bar.", "HUD", false, true, 4, 240) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.world == null) return new int[]{0, 0};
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
                // 0 ticks = 06:00 in Minecraft
                long shifted = (tickInDay + 6000L) % 24000L;
                int mcHour = (int) (shifted / 1000L);
                int mcMin = (int) ((shifted % 1000L) * 60L / 1000L);
                boolean isDay = tickInDay < 12000L;
                float cyclePct = tickInDay / 24000f;

                String dayTxt = "DAY " + day;
                String clockTxt = String.format(java.util.Locale.ROOT, "%02d:%02d", mcHour, mcMin);
                int phaseCol = isDay ? (tickInDay > 11000L ? 0xFFF97316 : 0xFFFBBF24) : 0xFF38BDF8;

                int innerW = Math.max(92, 8 + tr.getWidth(dayTxt) + 10 + tr.getWidth(clockTxt));
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 12;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, phaseCol);
                Gfx.text(c, tr, dayTxt, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, clockTxt, rx - tr.getWidth(clockTxt), y + 4, phaseCol, cfg.shadow);

                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 2, 0x22FFFFFF);
                c.fill(cx, barY, cx + Math.max(2, Math.round(innerW * cyclePct)), barY + 2, phaseCol);
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("server", "Server Address", "Displays server host or Singleplayer with live player count badge.", "HUD", false, true, 4, 282) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                Config cfg = Config.get();
                var tr = Hud.tr();
                ServerInfo si = mc.getCurrentServerEntry();
                boolean local = si == null;
                String addr = local ? "Singleplayer" : si.address;
                if (addr.length() > 24) addr = addr.substring(0, 23) + "..";
                int players = 0;
                try {
                    if (mc.getNetworkHandler() != null) players = mc.getNetworkHandler().getPlayerList().size();
                } catch (Throwable ignored) {}
                String meta = local ? "LOCAL" : (players > 0 ? players + " ON" : "MP");
                int badgeCol = local ? 0xFF38BDF8 : 0xFF34D399;

                int innerW = 8 + tr.getWidth(addr) + 10 + tr.getWidth(meta);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, badgeCol);
                Gfx.text(c, tr, addr, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, meta, rx - tr.getWidth(meta), y + 4, badgeCol, cfg.shadow);
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("speed", "Speed", "Horizontal & 3D velocity speedometer with acceleration colors and pace meter.", "HUD", false, true, 260, 4) {
            private double x, yPos, z, speed, smooth, prevSmooth;
            private boolean sampled;

            @Override
            public void tick(MinecraftClient mc) {
                if (mc.player == null) { sampled = false; speed = smooth = prevSmooth = 0; return; }
                double nx = mc.player.getX(), ny = mc.player.getY(), nz = mc.player.getZ();
                if (sampled) {
                    double dx = nx - x, dy = ny - yPos, dz = nz - z;
                    double inst = (mc.player.getAbilities().flying || Math.abs(dy) > 0.35)
                            ? Math.sqrt(dx * dx + dy * dy + dz * dz) * 20.0
                            : Math.sqrt(dx * dx + dz * dz) * 20.0;
                    speed = Math.min(120.0, inst);
                    prevSmooth = smooth;
                    smooth = smooth + (speed - smooth) * 0.35;
                }
                x = nx; yPos = ny; z = nz; sampled = true;
            }

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();

                double val = editing && smooth < 0.05 ? 5.61 : smooth;
                String num = String.format(java.util.Locale.ROOT, "%.2f", val);
                String unit = " b/s";
                String tag = mc.player.getAbilities().flying ? "FLY"
                        : val > 11.5 ? "BOOST"
                        : mc.player.isSprinting() ? "SPRINT" : "WALK";

                int innerW = Math.max(96, tr.getWidth(num + unit) + 10 + tr.getWidth(tag));
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 12;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                int valCol = !cfg.dynamicColors ? 0xFFF1F5F9
                        : (val - prevSmooth > 0.08 ? 0xFF34D399 : (prevSmooth - val > 0.12 ? 0xFFFBBF24 : 0xFFF1F5F9));

                Gfx.text(c, tr, num, cx, y + 4, valCol, cfg.shadow);
                Gfx.text(c, tr, unit, cx + tr.getWidth(num), y + 4, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, tag, rx - tr.getWidth(tag), y + 4, cfg.accentColor(), cfg.shadow);

                double scaleMax = val > 12.0 ? 35.0 : 12.0;
                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 2, 0x22FFFFFF);
                int fw = val < 0.05 ? 0 : Math.max(2, Math.min(innerW, (int) Math.round((val / scaleMax) * innerW)));
                if (fw > 0) c.fill(cx, barY, cx + fw, barY + 2, cfg.dynamicColors ? valCol : cfg.accentColor());

                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("saturation", "Saturation", "AppleSkin-style golden saturation & hunger bars with sprint threshold alert.", "HUD", false, true, 260, 26) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();
                var hm = mc.player.getHungerManager();
                float sat = Math.max(0f, Math.min(20f, hm.getSaturationLevel()));
                int food = Math.max(0, Math.min(20, hm.getFoodLevel()));

                String sLbl = "SAT ";
                String sVal = String.format(java.util.Locale.ROOT, "%.1f", sat);
                String fVal = food + "/20";
                int innerW = Math.max(96, tr.getWidth(sLbl + sVal) + 10 + tr.getWidth(fVal));
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 13;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, 0xFFFBBF24);
                Gfx.text(c, tr, sLbl, cx + 7, y + 4, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, sVal, cx + 7 + tr.getWidth(sLbl), y + 4, 0xFFFBBF24, cfg.shadow);
                int fCol = cfg.dynamicColors ? (food <= 6 ? 0xFFFB7185 : food <= 14 ? 0xFF38BDF8 : 0xFF34D399) : 0xFFCBD5E1;
                Gfx.text(c, tr, fVal, rx - tr.getWidth(fVal), y + 4, fCol, cfg.shadow);

                // Dual hunger + golden saturation meter (0..20)
                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 3, 0x22FFFFFF);
                int foodW = Math.round((food / 20f) * innerW);
                if (foodW > 0) c.fill(cx, barY, cx + foodW, barY + 3, Hud.withAlpha(fCol, 0xB8));
                int satW = Math.round((sat / 20f) * innerW);
                if (satW > 0) c.fill(cx, barY + 1, cx + satW, barY + 3, 0xFFFBBF24);

                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("itemcount", "Item Counter", "Held item icon, current stack vs. total inventory supply (plus ammo for bows).", "HUD", false, true, 260, 48) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();
                ItemStack held = mc.player.getMainHandStack();
                if (held.isEmpty()) {
                    if (!editing) return new int[]{0, 0};
                    return Hud.oneLine(c, x, y, "Item Counter");
                }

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
                String sub = ranged
                        ? ("AMMO " + arrows)
                        : ("STACK " + held.getCount() + " | TOTAL " + totalSame);

                int textW = Math.max(tr.getWidth(name), tr.getWidth(sub));
                int totalW = Hud.cardInset() + 20 + textW + Hud.cardPadX();
                int totalH = Math.max(22, tr.fontHeight * 2 + 7);
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;

                c.drawItem(held, cx, y + (totalH - 16) / 2);
                Gfx.text(c, tr, name, cx + 20, y + 3, 0xFFF1F5F9, cfg.shadow);
                int subCol = ranged && arrows == 0 ? 0xFFFB7185 : cfg.accentColor();
                Gfx.text(c, tr, sub, cx + 20, y + 4 + tr.fontHeight, subCol, cfg.shadow);
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("biome", "Biome", "Clean formatted biome name with environment accent color and dimension tag.", "HUD", false, true, 260, 70) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null || mc.world == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();

                String raw = mc.world.getBiome(mc.player.getBlockPos()).getKey()
                        .map(k -> k.getValue().getPath()).orElse("unknown");
                String[] parts = raw.split("_");
                StringBuilder nice = new StringBuilder();
                for (String p : parts) {
                    if (p.isEmpty()) continue;
                    if (nice.length() > 0) nice.append(' ');
                    nice.append(Character.toUpperCase(p.charAt(0))).append(p.substring(1));
                }
                String name = nice.isEmpty() ? "Unknown" : nice.toString();

                String dim = mc.world.getRegistryKey().getValue().getPath();
                String dimTag = "the_nether".equals(dim) ? "NETHER" : "the_end".equals(dim) ? "END" : "OW";
                int envCol = cfg.accentColor();
                if (cfg.dynamicColors) {
                    if (raw.contains("nether") || raw.contains("crimson") || raw.contains("basalt") || raw.contains("soul")) envCol = 0xFFFB7185;
                    else if (raw.contains("end") || raw.contains("deep_dark") || raw.contains("mushroom")) envCol = 0xFFA78BFA;
                    else if (raw.contains("snow") || raw.contains("ice") || raw.contains("frozen") || raw.contains("ocean") || raw.contains("cold")) envCol = 0xFF38BDF8;
                    else if (raw.contains("desert") || raw.contains("badlands") || raw.contains("savanna") || raw.contains("mesa")) envCol = 0xFFFBBF24;
                    else envCol = 0xFF34D399;
                }

                int innerW = 8 + tr.getWidth(name) + 10 + tr.getWidth(dimTag);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, envCol);
                Gfx.text(c, tr, name, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, dimTag, rx - tr.getWidth(dimTag), y + 4, envCol, cfg.shadow);
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("light", "Light Level", "Block & sky light meter with 1.18+ mob-spawnable block warning.", "HUD", false, true, 260, 92) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null || mc.world == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();
                var pos = mc.player.getBlockPos();
                int block = mc.world.getLightLevel(net.minecraft.world.LightType.BLOCK, pos);
                int sky = mc.world.getLightLevel(net.minecraft.world.LightType.SKY, pos);

                String left = "BL " + block + "  SL " + sky;
                String status = block == 0 ? "SPAWN" : block <= 7 ? "DIM" : "SAFE";
                int stCol = block == 0 ? 0xFFFB7185 : block <= 7 ? 0xFFFBBF24 : 0xFF34D399;

                int innerW = Math.max(96, tr.getWidth(left) + 10 + tr.getWidth(status));
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 12;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Gfx.text(c, tr, left, cx, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, status, rx - tr.getWidth(status), y + 4, cfg.dynamicColors ? stCol : cfg.accentColor(), cfg.shadow);

                // 0..15 block-light meter
                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 2, 0x22FFFFFF);
                if (block > 0) {
                    int fw = Math.max(2, Math.round((block / 15f) * innerW));
                    c.fill(cx, barY, cx + fw, barY + 2, cfg.dynamicColors ? stCol : cfg.accentColor());
                }
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("reachdisplay", "Crosshair Reach", "Changes crosshair indicators when an entity is in reach (<=3b), approaching (3-6b), or hit.", "HUD", true, false, 0, 0) {
            @Override
            public void onToggle(boolean on) {
                Features.reachDisplayOn = on;
            }
        });

        ALL.add(new Module("durabilityalerts", "Durability Alerts", "Pulsing low-durability gear alert with item icons, % left, and warning bars.", "HUD", false, true, 260, 136) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();

                List<ItemStack> warn = new ArrayList<>();
                var inv = mc.player.getInventory();
                for (int i = 0; i < inv.size() && warn.size() < 4; i++) {
                    ItemStack st = inv.getStack(i);
                    if (st.isEmpty() || !st.isDamageable()) continue;
                    int max = Math.max(1, st.getMaxDamage());
                    int rem = Math.max(0, max - st.getDamage());
                    if (rem <= Math.max(2, (int) (max * 0.15))) warn.add(st);
                }

                if (warn.isEmpty()) {
                    if (!editing) return new int[]{0, 0};
                    return Hud.oneLine(c, x, y, "Durability Alerts (<=15%)");
                }

                int maxTextW = 74;
                List<String> lines = new ArrayList<>();
                for (ItemStack st : warn) {
                    int max = Math.max(1, st.getMaxDamage());
                    int rem = Math.max(0, max - st.getDamage());
                    int pct = Math.max(0, Math.round(rem * 100f / max));
                    String s = rem + " (" + pct + "%)";
                    lines.add(s);
                    maxTextW = Math.max(maxTextW, tr.getWidth("LOW " + s));
                }

                int totalW = Hud.cardInset() + 20 + maxTextW + Hud.cardPadX();
                int totalH = 6 + warn.size() * 17;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int pulseAlpha = 26 + (int) (Math.abs(Math.sin(System.currentTimeMillis() / 220.0)) * 55);

                for (int i = 0; i < warn.size(); i++) {
                    ItemStack st = warn.get(i);
                    int max = Math.max(1, st.getMaxDamage());
                    int rem = Math.max(0, max - st.getDamage());
                    double ratio = rem / (double) max;
                    int ry = y + 3 + i * 17;

                    Hud.round(c, cx - 1, ry, 20 + maxTextW, 16, Hud.withAlpha(0xFFFB7185, pulseAlpha));
                    c.drawItem(st, cx, ry);
                    Gfx.text(c, tr, "LOW", cx + 20, ry + 2, 0xFFFB7185, cfg.shadow);
                    String val = lines.get(i);
                    Gfx.text(c, tr, val, cx + 20 + tr.getWidth("LOW "), ry + 2, 0xFFF1F5F9, cfg.shadow);
                    c.fill(cx + 20, ry + 12, cx + 20 + maxTextW, ry + 14, 0x26FFFFFF);
                    c.fill(cx + 20, ry + 12, cx + 20 + Math.max(2, (int) Math.round(ratio * maxTextW)), ry + 14, 0xFFFB7185);
                }
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("targethealth", "Target Health", "Shows a clean health bar above entities' heads within a 30-block radius.", "HUD", true, false, 0, 0) {
            @Override
            public void onToggle(boolean on) {
                Features.targetHealthOn = on;
            }
        });

        ALL.add(new Module("tnttimer", "TNT Timer", "3D countdown & fuse bar over primed TNT plus nearest-fuse HUD alert.", "HUD", false, true, 260, 246) {
            @Override
            public void onToggle(boolean on) {
                Features.tntTimerOn = on;
            }

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null || mc.world == null) return new int[]{0, 0};
                Config cfg = Config.get();
                var tr = Hud.tr();

                TntEntity tnt = Hud.nearestTnt();
                if (tnt == null && !editing) return new int[]{0, 0};

                int ticks = tnt == null ? 48 : Math.max(0, tnt.getFuse());
                double sec = ticks / 20.0;
                float ratio = Math.max(0f, Math.min(1f, ticks / 80f));
                int col = sec < 1.0 ? 0xFFFB7185 : sec < 2.0 ? 0xFFFBBF24 : 0xFF34D399;

                String label = "TNT ";
                String time = String.format(java.util.Locale.ROOT, "%.1fs", sec);
                int innerW = Math.max(76, tr.getWidth(label + time) + 8);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 12;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Gfx.text(c, tr, label, cx, y + 4, 0xFFF1F5F9, cfg.shadow);
                Gfx.text(c, tr, time, rx - tr.getWidth(time), y + 4, col, cfg.shadow);
                int barY = y + tr.fontHeight + 6;
                c.fill(cx, barY, cx + innerW, barY + 2, 0x22FFFFFF);
                c.fill(cx, barY, cx + Math.max(2, Math.round(innerW * ratio)), barY + 2, col);
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("packdisplay", "Pack Display", "Clean list of active custom resource packs (hiding built-in defaults).", "HUD", false, true, 260, 268) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                Config cfg = Config.get();
                var tr = Hud.tr();
                List<String> packs = new ArrayList<>();
                try {
                    Object manager = mc.getResourcePackManager();
                    for (var method : manager.getClass().getMethods()) {
                        if (method.getName().equals("getEnabledProfiles") && method.getParameterCount() == 0) {
                            Object value = method.invoke(manager);
                            if (value instanceof java.util.Collection<?> profiles) {
                                for (Object profile : profiles) {
                                    String raw = profile.getClass().getMethod("getId").invoke(profile).toString();
                                    if ("vanilla".equals(raw) || "fabric".equals(raw) || "fabric-api".equals(raw) || raw.startsWith("fabric-")) continue;
                                    if (raw.startsWith("file/")) raw = raw.substring(5);
                                    if (raw.endsWith(".zip")) raw = raw.substring(0, raw.length() - 4);
                                    if (raw.length() > 24) raw = raw.substring(0, 23) + "..";
                                    packs.add(raw);
                                }
                            }
                        }
                    }
                } catch (Throwable ignored) {}

                if (packs.isEmpty()) packs.add("Vanilla Default");
                int shown = Math.min(3, packs.size());
                int maxW = tr.getWidth("PACKS  " + packs.size());
                for (int i = 0; i < shown; i++) maxW = Math.max(maxW, 8 + tr.getWidth(packs.get(i)));
                if (packs.size() > 3) maxW = Math.max(maxW, tr.getWidth("+" + (packs.size() - 3) + " more"));

                int rows = 1 + shown + (packs.size() > 3 ? 1 : 0);
                int lh = tr.fontHeight + 2;
                int totalW = Hud.cardInset() + Math.max(88, maxW) + Hud.cardPadX();
                int totalH = 5 + rows * lh;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Gfx.text(c, tr, "PACKS", cx, y + 4, 0xFF94A3B8, cfg.shadow);
                String cnt = String.valueOf(packs.get(0).equals("Vanilla Default") ? 0 : packs.size());
                Gfx.text(c, tr, cnt, rx - tr.getWidth(cnt), y + 4, cfg.accentColor(), cfg.shadow);
                for (int i = 0; i < shown; i++) {
                    int ry = y + 4 + (i + 1) * lh;
                    Hud.dot(c, cx, ry + 2, cfg.accentColor());
                    Gfx.text(c, tr, packs.get(i), cx + 8, ry, 0xFFF1F5F9, cfg.shadow);
                }
                if (packs.size() > 3) {
                    Gfx.text(c, tr, "+" + (packs.size() - 3) + " more", cx + 8, y + 4 + (shown + 1) * lh, 0xFF64748B, cfg.shadow);
                }
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("waypoint", "Waypoint", "Press X to save a waypoint with 3D world marker, compass pip, and live distance.", "Utility", false, true, 260, 202) {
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
                    if (!editing) return new int[]{0, 0};
                    return Hud.oneLine(c, x, y, "Waypoint (press X)");
                }
                double d = Math.sqrt(mc.player.squaredDistanceTo(p[0] + .5, p[1] + .5, p[2] + .5));
                String dist = d < 5.0 ? "HERE" : (d >= 1000.0
                        ? String.format(java.util.Locale.ROOT, "%.1fkm", d / 1000.0)
                        : String.format(java.util.Locale.ROOT, "%.0fm", d));
                String coords = p[0] + " " + p[1] + " " + p[2];
                int innerW = Math.max(94, Math.max(tr.getWidth("WP  " + dist) + 8, tr.getWidth(coords)));
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight * 2 + 9;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                int rx = x + totalW - Hud.cardPadX();

                Hud.dot(c, cx, y + 6, 0xFFFBBF24);
                Gfx.text(c, tr, "WP", cx + 7, y + 4, 0xFF94A3B8, cfg.shadow);
                Gfx.text(c, tr, dist, rx - tr.getWidth(dist), y + 4, d < 5.0 ? 0xFF34D399 : 0xFFFBBF24, cfg.shadow);
                Gfx.text(c, tr, coords, cx, y + 4 + tr.fontHeight + 2, 0xFFF1F5F9, cfg.shadow);
                return new int[]{totalW, totalH};
            }
        });

        // 1) Perf Monitor (merges Frame Diagnostics + Lag Spike + Optimization Mods, zero-alloc 4Hz cache)
        ALL.add(new Module("framediagnostics", "Perf Monitor", "Zero-alloc AVG/1% low FPS, frame ms, tick-spike alert, and cached optimization stack.", "Performance", false, true, 260, 290) {
            private long lastFormatNs, lastSpike = -1;
            private int lastAvg = -1, lastLow = -1;
            private String line1 = "Measuring frame times...";
            private String line2;

            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                Config cfg = Config.get();
                var tr = Hud.tr();
                long now = System.nanoTime();
                int avg = FpsMetrics.averageFps();
                int low = FpsMetrics.onePercentLow();
                long spike = FpsMetrics.recentSpikeMs();

                if (line2 == null) {
                    int n = PerformanceIntegration.optimizationModCount();
                    int tot = PerformanceIntegration.optimizationModTotal();
                    line2 = "OPT " + n + "/" + tot + " · " + (n > 0 ? PerformanceIntegration.optimizationSummary() : "Vanilla");
                    if (line2.length() > 42) {
                        line2 = "OPT " + n + "/" + tot + " active";
                    }
                }
                if (now - lastFormatNs >= 250_000_000L || avg != lastAvg || low != lastLow || spike != lastSpike) {
                    lastFormatNs = now;
                    lastAvg = avg;
                    lastLow = low;
                    lastSpike = spike;
                    if (FpsMetrics.windowSeconds() < 0.8 && avg == 0) {
                        line1 = "Measuring frame times...";
                    } else {
                        String lowStr = FpsMetrics.hasFullWindow() ? String.valueOf(low) : "~" + low;
                        String msStr = String.format(java.util.Locale.ROOT, "%.2f", FpsMetrics.averageMs());
                        line1 = "AVG " + avg + " · 1% " + lowStr + " · " + msStr + "ms";
                    }
                }

                String spikeTag = spike > 0 ? "  SPIKE " + spike + "ms" : "";
                int l1W = tr.getWidth(line1) + (spike > 0 ? tr.getWidth(spikeTag) : 0);
                int innerW = Math.max(l1W + 8, tr.getWidth(line2));
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight * 2 + 10;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;

                int dotCol = spike > 0 ? 0xFFFB7185 : (avg > 0 ? Hud.tierColor(avg >= 120 ? 1.0 : avg >= 60 ? 0.6 : 0.2) : 0xFF38BDF8);
                Hud.dot(c, cx, y + 6, dotCol);
                Gfx.text(c, tr, line1, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                if (spike > 0) {
                    Gfx.text(c, tr, spikeTag, cx + 8 + tr.getWidth(line1), y + 4, 0xFFFB7185, cfg.shadow);
                }
                Gfx.text(c, tr, line2, cx, y + 4 + tr.fontHeight + 2, 0xFF94A3B8, cfg.shadow);
                return new int[]{totalW, totalH};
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
                if (mc.player == null) return new int[]{0, 0};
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
                if (state == null) return new int[]{0, 0};

                int innerW = 8 + tr.getWidth(state);
                int totalW = Hud.cardInset() + innerW + Hud.cardPadX();
                int totalH = tr.fontHeight + 7;
                int inset = Hud.cardFrame(c, x, y, totalW, totalH);
                int cx = x + inset;
                Hud.dot(c, cx, y + 6, dotCol);
                Gfx.text(c, tr, state, cx + 8, y + 4, 0xFFF1F5F9, cfg.shadow);
                return new int[]{totalW, totalH};
            }
        });

        ALL.add(new Module("invhud", "Inventory HUD", "Transparent 9x3 inventory grid with slot frames, stack overlays, and free slot count.", "HUD", false, true, 4, 200) {
            @Override
            public int[] draw(DrawContext c, int x, int y, boolean editing) {
                MinecraftClient mc = mc();
                if (mc.player == null) return new int[]{0, 0};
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
                if (cfg.background) {
                    if (cfg.glassHud) {
                        Hud.glassPanel(c, x, y, w, h, 0x48090C12, 0x2AFFFFFF);
                        c.fill(x + 2, y + 1, x + w - 2, y + 2, 0x14FFFFFF);
                    } else {
                        Hud.round(c, x, y, w, h, 0x44000000);
                    }
                }
                int freeCol = cfg.dynamicColors
                        ? (empty == 0 ? 0xFFFB7185 : empty <= 5 ? 0xFFFBBF24 : 0xFF34D399)
                        : cfg.accentColor();
                Gfx.text(c, tr, "INV", x + 5, y + 3, 0xFF94A3B8, cfg.shadow);
                String freeTxt = empty + " FREE";
                Gfx.text(c, tr, freeTxt, x + w - 5 - tr.getWidth(freeTxt), y + 3, freeCol, cfg.shadow);

                int gridX = x + 4;
                int gridY = y + headerH + 2;
                for (int i = 0; i < 27; i++) {
                    int sx = gridX + (i % 9) * 18;
                    int sy = gridY + (i / 9) * 18;
                    if (cfg.background) {
                        Hud.round(c, sx, sy, 17, 17, 0x18FFFFFF);
                    }
                    ItemStack st = inv.getStack(9 + i);
                    if (st.isEmpty()) continue;
                    c.drawItem(st, sx, sy);
                    Gfx.stackOverlay(c, tr, st, sx, sy);
                }
                return new int[]{w, h};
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

        ALL.add(new Module("hurtcam", "No Hurt Camera", "Disables or dials down screen shake when taking damage (0%-100% in Settings).", "Visual", false, false, 0, 0) {
            private Object saved;
            private void restore(MinecraftClient mc) {
                if (saved == null || mc == null || mc.options == null) return;
                try { PerformanceIntegration.setOption(mc.options.getDamageTiltStrength(), saved, false); } catch (Throwable ignored) {}
                saved = null;
            }
            @Override public void stop(MinecraftClient mc) { restore(mc); }
            @Override public void tick(MinecraftClient mc) {
                if (mc == null || mc.options == null) return;
                try {
                    var opt = mc.options.getDamageTiltStrength();
                    if (isEnabled()) {
                        if (saved == null) saved = PerformanceIntegration.getOptionValue(opt);
                        double target = Config.get().hurtCamIntensity;
                        PerformanceIntegration.setOption(opt, saved instanceof Double ? Double.valueOf(target) : Float.valueOf((float) target), false);
                    } else if (saved != null) restore(mc);
                } catch (Throwable ignored) { }
            }
        });

        // 2) Idle FPS Limiter (Dynamic FPS aware; only writes on focus transitions & never captures <=60 as baseline)
        ALL.add(new Module("unfocusedfps", "Idle FPS Limiter", "Caps FPS only while unfocused (defers to Dynamic FPS mod when installed).", "Performance", false, false, 0, 0) {
            private Integer savedMax;
            private Boolean lastFocused;

            private void restore(MinecraftClient mc) {
                if (savedMax == null || mc == null || mc.options == null) return;
                try { PerformanceIntegration.setOption(mc.options.getMaxFps(), savedMax, false); } catch (Throwable ignored) {}
                savedMax = null;
                lastFocused = null;
            }

            @Override public void stop(MinecraftClient mc) { restore(mc); }
            @Override public void onToggle(boolean on) {
                if (!on) restore(mc());
                else if (PerformanceIntegration.hasDynamicFps()) {
                    Chat.info("Dynamic FPS mod detected — Idle FPS Limiter defers to it so your frame cap stays unlocked.");
                }
            }

            @Override public void tick(MinecraftClient mc) {
                if (mc == null || mc.options == null) return;
                if (!isEnabled() || PerformanceIntegration.hasDynamicFps()) { restore(mc); return; }
                boolean focused = mc.isWindowFocused();
                if (lastFocused != null && lastFocused == focused) return;
                lastFocused = focused;
                try {
                    var opt = mc.options.getMaxFps();
                    if (!focused) {
                        if (savedMax == null) {
                            Object cur = PerformanceIntegration.getOptionValue(opt);
                            int baseline = cur instanceof Integer i ? i : 260;
                            savedMax = baseline <= 60 ? 260 : baseline;
                        }
                        int target = Config.get().unfocusedFpsTarget;
                        if (savedMax > target) {
                            PerformanceIntegration.setOption(opt, target, false);
                        }
                    } else if (savedMax != null) {
                        PerformanceIntegration.setOption(opt, savedMax, false);
                        savedMax = null;
                    }
                } catch (Throwable ignored) {}
            }
        });

        // 3) FPS Boost (strictly lowers only heavier settings once; zero per-tick polling & never worsens view/sim/entity dist)
        ALL.add(new Module("fpsboost", "FPS Boost", "Safe one-shot FPS boost (trims heavier particles/clouds/shadows/entities without touching chunks).", "Performance", false, false, 0, 0) {
            private Object savedBlend, savedClouds, savedEntityDist, savedShadows, savedParticles;
            private boolean applied;

            private void restore(MinecraftClient mc) {
                if (!applied || mc == null || mc.options == null) return;
                try {
                    if (savedBlend != null) PerformanceIntegration.setOption(mc.options.getBiomeBlendRadius(), savedBlend, true);
                    if (savedClouds != null) PerformanceIntegration.setOption(mc.options.getCloudRenderMode(), savedClouds, true);
                    if (savedEntityDist != null) PerformanceIntegration.setOption(mc.options.getEntityDistanceScaling(), savedEntityDist, true);
                    if (savedShadows != null) PerformanceIntegration.setOption(mc.options.getEntityShadows(), savedShadows, true);
                    if (savedParticles != null) PerformanceIntegration.setOption(mc.options.getParticles(), savedParticles, true);
                } catch (Throwable ignored) {}
                savedBlend = savedClouds = savedEntityDist = savedShadows = savedParticles = null;
                applied = false;
            }

            @Override public void stop(MinecraftClient mc) { restore(mc); }
            @Override public void onToggle(boolean on) {
                if (!on) restore(mc());
            }

            @Override public void tick(MinecraftClient mc) {
                if (mc == null || mc.options == null) return;
                if (!isEnabled()) { restore(mc); return; }
                if (applied) return;
                applied = true; // mark first so an unsupported option never causes a 20Hz retry storm
                Config cfg = Config.get();
                try {
                    Object curBlend = PerformanceIntegration.getOptionValue(mc.options.getBiomeBlendRadius());
                    if (curBlend instanceof Integer b && b > 1) {
                        savedBlend = curBlend;
                        PerformanceIntegration.setOption(mc.options.getBiomeBlendRadius(), 1, true);
                    }
                    if (cfg.fpsNoClouds) {
                        Object curClouds = PerformanceIntegration.getOptionValue(mc.options.getCloudRenderMode());
                        if (curClouds != null && curClouds != net.minecraft.client.option.CloudRenderMode.OFF) {
                            savedClouds = curClouds;
                            PerformanceIntegration.setOption(mc.options.getCloudRenderMode(), net.minecraft.client.option.CloudRenderMode.OFF, true);
                        }
                    }
                    Object curDist = PerformanceIntegration.getOptionValue(mc.options.getEntityDistanceScaling());
                    if (curDist instanceof Double d && d > cfg.fpsEntityDist + 0.01) {
                        savedEntityDist = curDist;
                        PerformanceIntegration.setOption(mc.options.getEntityDistanceScaling(), (double) cfg.fpsEntityDist, true);
                    }
                    if (cfg.fpsNoShadows) {
                        Object curShadows = PerformanceIntegration.getOptionValue(mc.options.getEntityShadows());
                        if (Boolean.TRUE.equals(curShadows)) {
                            savedShadows = curShadows;
                            PerformanceIntegration.setOption(mc.options.getEntityShadows(), false, true);
                        }
                    }
                    if (cfg.fpsMinimalParticles) {
                        Object curParticles = PerformanceIntegration.getOptionValue(mc.options.getParticles());
                        if (PerformanceIntegration.setEnumIfNot(mc.options.getParticles(), "Particles", "MINIMAL", null, null)) {
                            savedParticles = curParticles;
                        }
                    }
                } catch (Throwable ignored) {}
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

        // 4) Optimize & Clean (merges Max FPS Profile + Memory Cleaner into one click)
        ALL.add(new ActionModule("memcleaner", "Optimize & Clean", "One-click Max FPS tune (unlocks VSync/FPS, trims heavy flags) + Java heap cleanup.", "Performance",
            PerformanceIntegration::applyMaxFpsProfile));

        Features.sync();
    }

    public static void applyProfile(String id, MinecraftClient mc) {
        Config cfg = Config.get();
        if ("pvp".equals(id)) {
            setGroup(true, "fps", "cps", "keys", "armor", "effects", "targethealth", "combo", "tnttimer",
                    "zoom", "freelook", "sprint", "lowfire", "lowshield", "scoreboardtweaks", "hurtcam", "timechanger");
            setGroup(false, "coords", "biome", "light", "day", "clock", "memory", "invhud", "packdisplay", "saturation", "bossbartweaks");
            cfg.timeMode = 1;
            cfg.hideScoreNumbers = true;
            cfg.hideScoreboard = false;
            Chat.info("Applied PvP Minimal profile.");
        } else if ("smp".equals(id)) {
            setGroup(true, "fps", "coords", "ping", "armor", "effects", "direction", "biome",
                    "shulkerpreview", "zoom", "freelook", "fullbright", "sprint", "waypoint", "lowfire", "lowshield");
            setGroup(false, "timechanger", "weatherchanger", "tnttimer", "combo", "bossbartweaks");
            cfg.timeMode = 0;
            cfg.weatherMode = 0;
            cfg.hideScoreboard = false;
            cfg.hideBossbar = false;
            Chat.info("Applied SMP Clean profile.");
        } else if ("maxfps".equals(id)) {
            setGroup(true, "fps", "fpsboost", "unfocusedfps", "lowfire");
            setGroup(false, "keys", "armor", "effects", "invhud", "packdisplay", "tnttimer", "weatherchanger");
            Chat.info(PerformanceIntegration.applyMaxFpsProfile(mc));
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
