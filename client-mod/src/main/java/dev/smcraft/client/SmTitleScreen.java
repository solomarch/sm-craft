package dev.smcraft.client;

import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.screen.multiplayer.MultiplayerScreen;
import net.minecraft.client.gui.screen.option.OptionsScreen;
import net.minecraft.client.gui.screen.world.SelectWorldScreen;
import net.minecraft.text.Text;

import java.util.ArrayList;
import java.util.List;

/**
 * SM Craft Obsidian OLED Liquid Glass home screen for non-modpack instances.
 */
public class SmTitleScreen extends Screen {
    private static final int BG = 0xFF09090B;
    private static final int CARD = 0xDC0D0D12;
    private static final int CARD_HOV = 0xEC181820;
    private static final int BORDER = 0x22FFFFFF;
    private static final int TEXT = 0xFFF8FAFC;
    private static final int MUTED = 0xFFA1A1AA;

    private final Input.Edge mouse;
    private record BtnHit(int x, int y, int w, int h, Runnable action) {
        boolean contains(int mx, int my) { return mx >= x && mx < x + w && my >= y && my < y + h; }
    }
    private final List<BtnHit> hits = new ArrayList<>();

    public SmTitleScreen() {
        super(Text.literal("SM Craft"));
        Input.beginScreen();
        this.mouse = new Input.Edge(Input.mouseDown(0));
    }

    @Override
    public boolean shouldCloseOnEsc() {
        return false;
    }

    public void renderBackground(DrawContext context) {}

    public void renderBackground(DrawContext context, int mouseX, int mouseY, float delta) {}

    @Override
    public void render(DrawContext c, int mx, int my, float delta) {
        hits.clear();
        MinecraftClient mc = MinecraftClient.getInstance();
        TextRenderer tr = mc.textRenderer;
        int w = this.width;
        int h = this.height;

        // Calm Obsidian OLED backdrop
        c.fill(0, 0, w, h, BG);

        // Top-right active account badge
        String user = mc.getSession() != null ? mc.getSession().getUsername() : "Player";
        String prof = Config.get().activeProfile == null || Config.get().activeProfile.isEmpty()
                ? "Custom" : Config.get().activeProfile;
        String badge = user + "  ·  " + prof;
        int bw = tr.getWidth(badge) + 20;
        int bx = w - bw - 14, by = 12;
        Hud.glassPanel(c, bx, by, bw, 22, CARD, BORDER);
        Gfx.text(c, tr, badge, bx + 10, by + 7, TEXT, false);

        // Centered Obsidian Glass home card
        int cardW = 248;
        int cardH = 266;
        int cx = (w - cardW) / 2;
        int cy = (h - cardH) / 2;
        Hud.glassPanel(c, cx, cy, cardW, cardH, CARD, 0x26FFFFFF);

        Gfx.drawLogo(c, cx + (cardW - 36) / 2, cy + 18, 36);
        String title = "SM CRAFT";
        String sub = "Obsidian Client  ·  " + mc.getGameVersion();
        Gfx.text(c, tr, title, cx + (cardW - tr.getWidth(title)) / 2, cy + 62, TEXT, false);
        Gfx.text(c, tr, sub, cx + (cardW - tr.getWidth(sub)) / 2, cy + 75, MUTED, false);

        int btnW = cardW - 36;
        int btnX = cx + 18;
        int btnY = cy + 96;

        btnY = drawButton(c, tr, btnX, btnY, btnW, 24, "Singleplayer", true, mx, my,
                () -> mc.setScreen(new SelectWorldScreen(this)));
        btnY = drawButton(c, tr, btnX, btnY, btnW, 24, "Multiplayer", false, mx, my,
                () -> mc.setScreen(new MultiplayerScreen(this)));
        btnY = drawButton(c, tr, btnX, btnY, btnW, 24, "SM Craft Menu", false, mx, my,
                () -> mc.setScreen(new MenuScreen()));

        int halfW = (btnW - 6) / 2;
        drawButton(c, tr, btnX, btnY, halfW, 22, "Mods", false, mx, my, () -> openMods(mc));
        btnY = drawButton(c, tr, btnX + halfW + 6, btnY, halfW, 22, "Options", false, mx, my,
                () -> mc.setScreen(new OptionsScreen(this, mc.options)));

        drawButton(c, tr, btnX, btnY + 4, btnW, 22, "Quit Game", false, mx, my, mc::scheduleStop);

        if (mouse.rising(Input.mouseDown(0))) {
            for (BtnHit hit : hits) {
                if (hit.contains(mx, my)) {
                    hit.action.run();
                    break;
                }
            }
        }
    }

    private int drawButton(DrawContext c, TextRenderer tr, int x, int y, int w, int h, String label, boolean primary, int mx, int my, Runnable action) {
        boolean hov = mx >= x && mx < x + w && my >= y && my < y + h;
        int bg = primary ? (hov ? 0xFFFFFFFF : 0xE6F8FAFC) : (hov ? CARD_HOV : 0xCC121218);
        int border = primary ? 0xFFFFFFFF : (hov ? 0x55FFFFFF : BORDER);
        int col = primary ? 0xFF09090B : (hov ? TEXT : 0xFFE4E4E7);
        Hud.glassPanel(c, x, y, w, h, bg, border);
        Gfx.text(c, tr, label, x + (w - tr.getWidth(label)) / 2, y + (h - tr.fontHeight) / 2, col, false);
        hits.add(new BtnHit(x, y, w, h, action));
        return y + h + 6;
    }

    private void openMods(MinecraftClient mc) {
        try {
            Class<?> cls = Class.forName("com.terraformersmc.modmenu.gui.ModsScreen");
            Screen s = (Screen) cls.getConstructor(Screen.class).newInstance(this);
            mc.setScreen(s);
            return;
        } catch (Throwable ignored) {}
        mc.setScreen(new MenuScreen());
    }
}
