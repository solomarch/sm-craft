package dev.smcraft.client;

import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.DrawContext;

import java.nio.file.Files;
import java.nio.file.Path;

/**
 * Branded SM Craft Obsidian OLED loading overlay for non-modpack instances.
 * Automatically disables itself whenever a modpack or custom splash mod is detected.
 */
public final class SplashGuard {
    private static Boolean cachedShow;

    private SplashGuard() {}

    public static boolean shouldShow() {
        if (cachedShow != null) return cachedShow;
        if (Boolean.getBoolean("smcraft.modpack")) {
            return cachedShow = false;
        }
        FabricLoader loader = FabricLoader.getInstance();
        for (String modId : new String[]{
                "drippyloadingscreen", "fancymenu", "customsplash",
                "loadingbackgrounds", "packmenu", "splash_screen", "custommainmenu"
        }) {
            if (loader.isModLoaded(modId)) {
                return cachedShow = false;
            }
        }
        Path gameDir = loader.getGameDir();
        for (String marker : new String[]{"manifest.json", "modrinth.index.json", "mmc-pack.json"}) {
            if (Files.exists(gameDir.resolve(marker))) {
                return cachedShow = false;
            }
        }
        return cachedShow = true;
    }

    public static void render(DrawContext c, int w, int h, float progress, float alpha) {
        if (alpha <= 0.01f) return;
        int a = Math.max(0, Math.min(255, Math.round(alpha * 255f)));
        int bg = (a << 24) | 0x09090B;
        c.fill(0, 0, w, h, bg);

        int cx = w / 2;
        int cy = h / 2;

        // Subtle glass card around the emblem
        int cardW = 240, cardH = 128;
        int cardX = cx - cardW / 2, cardY = cy - cardH / 2;
        int panelBg = (Math.round(alpha * 0xDC) << 24) | 0x0D0D12;
        int border = (Math.round(alpha * 0x26) << 24) | 0xFFFFFF;
        Hud.glassPanel(c, cardX, cardY, cardW, cardH, panelBg, border);

        Gfx.drawLogo(c, cx - 20, cardY + 18, 40);

        TextRenderer tr = MinecraftClient.getInstance().textRenderer;
        if (tr != null) {
            int titleCol = (a << 24) | 0xF8FAFC;
            int subCol = (Math.round(alpha * 0xA3) << 24) | 0xA3A8B2;
            String title = "SM CRAFT";
            String sub = "Preparing client & optimizations...";
            Gfx.text(c, tr, title, cx - tr.getWidth(title) / 2, cardY + 66, titleCol, false);
            Gfx.text(c, tr, sub, cx - tr.getWidth(sub) / 2, cardY + 80, subCol, false);
        }

        int barW = 176, barH = 4;
        int barX = cx - barW / 2, barY = cardY + 100;
        int track = (Math.round(alpha * 0x24) << 24) | 0xFFFFFF;
        int fill = (a << 24) | 0xFFFFFF;
        c.fill(barX, barY, barX + barW, barY + barH, track);
        float p = Math.max(0.05f, Math.min(1.0f, progress));
        int fw = Math.round(barW * p);
        if (fw > 0) {
            c.fill(barX, barY, barX + fw, barY + barH, fill);
        }
    }
}
