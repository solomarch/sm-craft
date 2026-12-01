package dev.solocraft.client;

import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.DrawContext;

import java.util.HashSet;
import java.util.List;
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
        // Modules the player has not moved are stacked automatically so nothing overlaps.
        int flowX = 4, flowY = 4, colW = 0;
        for (Module m : Modules.ALL) {
            if (!m.hasHud || !m.isEnabled() || isBroken(m)) continue;
            boolean placed = m.hasSavedPos();
            int x = placed ? Math.max(0, Math.min(m.x(), sw - 10)) : flowX;
            int y = placed ? Math.max(0, Math.min(m.y(), sh - 10)) : flowY;
            int[] size;
            Gfx.pushScale(c, s);
            try {
                size = m.draw(c, Math.round(x / s), Math.round(y / s), editing);
            } catch (Throwable t) {
                markBroken(m, t);
                continue;
            } finally {
                Gfx.pop(c);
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
            glassPanel(c, x, y, bw, bh, 0xBD090C12, 0x26FFFFFF);
            c.fill(x + 2, y + 1, x + bw - 2, y + 2, 0x10FFFFFF);
            if (accentBar) {
                c.fill(x + 2, y + 3, x + 4, y + bh - 3, cfg.accentColor());
            }
        } else if (cfg.background) {
            c.fill(x, y, x + bw, y + bh, 0x90000000);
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
