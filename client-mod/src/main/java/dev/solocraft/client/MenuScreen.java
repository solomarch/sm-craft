package dev.solocraft.client;

import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.text.OrderedText;
import net.minecraft.text.Text;
import org.lwjgl.glfw.GLFW;

import java.util.ArrayList;
import java.util.List;

/**
 * Obsidian Glass + Deep OLED Studio menu: sidebar categories & quick profiles,
 * search, module cards, keybind manager, and scrollable categorized settings.
 */
public class MenuScreen extends Screen {
    private static final int BASE_W = 580, BASE_H = 368;
    private static final int BORDER = 0x18FFFFFF;
    private static final int TEXT = 0xFFF2F2F2;
    private static final int MUTED = 0xFFA3A3A8;
    private static final int DIM = 0xFF6B6B73;

    private static int bgCol() { return Config.MENU_BG[Config.get().menuTheme]; }
    private static int sidebarCol() { return Config.MENU_SIDEBAR[Config.get().menuTheme]; }
    private static int cardCol() { return Config.MENU_CARD[Config.get().menuTheme]; }
    private static int cardHoverCol() { return Config.MENU_CARD_HOVER[Config.get().menuTheme]; }

    private enum Tab { MODS, KEYBINDS, SETTINGS }

    private Tab tab = Tab.MODS;
    private String category = "All";
    private final Input.Typing search = new Input.Typing();
    private boolean searchFocused;
    private int px, py, pw, ph;
    private int scrollRows;
    private int settingsScroll;
    private int settingsMaxScroll;
    private int settingsClipTop, settingsClipBottom;

    private final KeybindPanel keys = new KeybindPanel();
    private final Input.Edge mouse;
    private final Input.Edge shift;
    private boolean failed;
    private String lastKeybindError = "";
    private String statusBanner = "";
    private long statusBannerUntil;

    private record Hit(int x, int y, int w, int h, Runnable action) {
        boolean in(double mx, double my) { return mx >= x && mx < x + w && my >= y && my < y + h; }
    }
    private final List<Hit> hits = new ArrayList<>();

    public MenuScreen() {
        super(Text.literal("SM Craft Client"));
        Input.beginScreen();
        mouse = new Input.Edge(Input.mouseDown(0));
        shift = new Input.Edge(Input.keyDown(GLFW.GLFW_KEY_RIGHT_SHIFT));
    }

    @Override
    public boolean shouldPause() {
        return false;
    }

    @Override
    public boolean shouldCloseOnEsc() {
        return !keys.isListening();
    }

    @Override
    public void removed() {
        Input.sticky(false);
        Config.save();
    }

    private float scale() {
        if (!Gfx.canScale()) return 1f;
        float fit = Math.min((width - 8f) / BASE_W, (height - 8f) / BASE_H);
        return Math.max(0.6f, Math.min(Config.get().menuScale, fit));
    }

    private List<Module> visible() {
        String q = search.text.toString().trim().toLowerCase();
        List<Module> out = new ArrayList<>();
        for (Module m : Modules.ALL) {
            boolean catOk = switch (category) {
                case "All" -> true;
                case "Favourites" -> Config.get().favourites.contains(m.id);
                default -> m.category.equals(category);
            };
            if (!catOk) continue;
            if (!q.isEmpty() && !(m.name.toLowerCase().contains(q) || m.description.toLowerCase().contains(q))) continue;
            out.add(m);
        }
        return out;
    }

    private int count(String cat) {
        int n = 0;
        for (Module m : Modules.ALL) {
            if (cat.equals("All") || (cat.equals("Favourites") ? Config.get().favourites.contains(m.id) : m.category.equals(cat))) n++;
        }
        return n;
    }

    public void renderBackground(DrawContext context) {}

    public void renderBackground(DrawContext context, int mouseX, int mouseY, float delta) {}

    @Override
    public void render(DrawContext c, int mx, int my, float delta) {
        try {
            renderMenu(c, mx, my, delta);
        } catch (Throwable t) {
            SoloClient.LOG.error("Menu error", t);
            Chat.error("menu error, closing it: " + Chat.brief(t));
            if (!failed) {
                failed = true;
                MinecraftClient.getInstance().execute(this::close);
            }
        }
    }

    private void renderMenu(DrawContext c, int rawX, int rawY, float delta) {
        float s = scale();
        int lw = Math.round(width / s), lh = Math.round(height / s);
        pw = Math.min(lw - 8, BASE_W);
        ph = Math.min(lh - 8, BASE_H);
        px = (lw - pw) / 2;
        py = (lh - ph) / 2;
        int mx = Math.round(rawX / s), my = Math.round(rawY / s);
        boolean searchable = tab == Tab.MODS || tab == Tab.KEYBINDS;

        boolean shiftNow = shift.rising(Input.keyDown(GLFW.GLFW_KEY_RIGHT_SHIFT));
        if (shiftNow && !keys.isListening()) {
            close();
            return;
        }
        boolean clicked = mouse.rising(Input.mouseDown(0));
        if (searchFocused && searchable && !keys.isListening()) {
            if (search.update()) scrollRows = 0;
        }

        super.render(c, rawX, rawY, delta);
        // Pure OLED black backdrop scrim
        c.fillGradient(0, 0, width, height, 0x1A000000, 0x38000000);

        hits.clear();
        Gfx.pushScale(c, s);
        try {
            drawMenu(c, mx, my);
        } finally {
            Gfx.pop(c);
        }

        // Dispatch clicks after drawMenu so hit-testing always matches the current frame.
        if (clicked) {
            boolean wasFocused = searchFocused;
            searchFocused = false;
            for (int i = hits.size() - 1; i >= 0; i--) {
                Hit h = hits.get(i);
                if (h.in(mx, my)) {
                    h.action.run();
                    break;
                }
            }
            if (searchFocused && !wasFocused) search.sync();
        }
    }

    private void drawMenu(DrawContext c, int mx, int my) {
        TextRenderer tr = Hud.tr();
        Config cfg = Config.get();
        int accent = cfg.accentColor();
        boolean searchable = tab == Tab.MODS || tab == Tab.KEYBINDS;

        // Outer pure OLED glassmorphism frame with opposite-corner faded rim glow
        Hud.glassPanel(c, px, py, pw, ph, bgCol(), cfg.glassGlowWithAlpha(0x28));

        // Header bar & hairline divider
        c.fill(px + 1, py + 31, px + pw - 1, py + 32, 0x1FFFFFFF);
        if (!Gfx.drawLogo(c, px + 10, py + 7, 18)) {
            drawBrandCrest(c, px + 10, py + 7, accent);
        }
        Gfx.text(c, tr, "SM Craft", px + 34, py + 12, TEXT, false);
        Gfx.text(c, tr, "CLIENT", px + 84, py + 12, accent, false);

        int tx = px + 132;
        tx = tabButton(c, tx, py + 7, "Mods", Tab.MODS, mx, my, accent);
        tx = tabButton(c, tx, py + 7, "Keybinds", Tab.KEYBINDS, mx, my, accent);
        tx = tabButton(c, tx, py + 7, "Settings", Tab.SETTINGS, mx, my, accent);

        if (!statusBanner.isEmpty() && System.currentTimeMillis() < statusBannerUntil) {
            int bw = tr.getWidth(statusBanner) + 12;
            int bx = px + pw - 26 - bw;
            if (bx > tx + 6) {
                Hud.glassPanel(c, bx, py + 8, bw, 16, cfg.accentWithAlpha(0x2A), accent);
                Gfx.text(c, tr, statusBanner, bx + 6, py + 12, accent, false);
            }
        }

        int cx = px + pw - 22;
        boolean closeHov = mx >= cx && mx < cx + 16 && my >= py + 8 && my < py + 24;
        Hud.glassPanel(c, cx, py + 8, 16, 16, closeHov ? 0x55FB7185 : cardCol(), closeHov ? 0xFFFB7185 : BORDER);
        Gfx.text(c, tr, "x", cx + 5, py + 12, closeHov ? 0xFFFFFFFF : MUTED, false);
        hits.add(new Hit(cx, py + 8, 16, 16, this::close));

        // Left sidebar surface
        int sbW = 120;
        c.fill(px + 1, py + 32, px + sbW, py + ph - 1, sidebarCol());
        c.fill(px + sbW, py + 32, px + sbW + 1, py + ph - 1, 0x1FFFFFFF);

        int sy = py + 39;
        Gfx.text(c, tr, "CATEGORIES", px + 11, sy, DIM, false);
        sy += 12;

        String[] cats = {"All", "Favourites", "HUD", "Visual", "Utility"};
        String[] labels = {"All Features", "Favourites", "HUD", "Visual", "Utility"};
        for (int i = 0; i < cats.length; i++) {
            final String cat = cats[i];
            boolean on = tab == Tab.MODS && category.equals(cat);
            int bx = px + 8, bw = sbW - 16;
            boolean hov = mx >= bx && mx < bx + bw && my >= sy && my < sy + 19;
            if (on) {
                Hud.glassPanel(c, bx, sy, bw, 19, cfg.accentWithAlpha(0x22), cfg.accentWithAlpha(0x66));
                c.fill(bx + 1, sy + 3, bx + 3, sy + 16, accent);
            } else if (hov) {
                Hud.glassPanel(c, bx, sy, bw, 19, cardHoverCol(), BORDER);
            }
            Gfx.text(c, tr, labels[i], bx + 8, sy + 6, on ? TEXT : MUTED, false);
            String n = String.valueOf(count(cat));
            Gfx.text(c, tr, n, bx + bw - 7 - tr.getWidth(n), sy + 6, on ? accent : DIM, false);
            hits.add(new Hit(bx, sy, bw, 19, () -> { tab = Tab.MODS; category = cat; scrollRows = 0; }));
            sy += 21;
        }

        // Quick Profiles section in sidebar
        sy += 8;
        Gfx.text(c, tr, "QUICK PROFILES", px + 11, sy, DIM, false);
        sy += 12;
        String[][] profiles = {
            {"pvp", "PvP Minimal"},
            {"smp", "SMP Clean"}
        };
        for (String[] p : profiles) {
            if (sy + 18 > py + ph - 48) break;
            int bx = px + 8, bw = sbW - 16;
            boolean hov = mx >= bx && mx < bx + bw && my >= sy && my < sy + 17;
            Hud.glassPanel(c, bx, sy, bw, 17, hov ? cardHoverCol() : cardCol(), hov ? cfg.accentWithAlpha(0x70) : BORDER);
            Gfx.text(c, tr, p[1], bx + 8, sy + 5, hov ? TEXT : MUTED, false);
            final String pid = p[0], plabel = p[1];
            hits.add(new Hit(bx, sy, bw, 17, () -> {
                Modules.applyProfile(pid, MinecraftClient.getInstance());
                statusBanner = plabel + " applied";
                statusBannerUntil = System.currentTimeMillis() + 2600;
            }));
            sy += 19;
        }

        // Bottom Publisher attribution & Edit HUD Layout pill
        int ey = py + ph - 31;
        Gfx.text(c, tr, "by SoLoMarch", px + 11, ey - 11, DIM, false);
        boolean eh = mx >= px + 8 && mx < px + sbW - 8 && my >= ey && my < ey + 23;
        Hud.glassPanel(c, px + 8, ey, sbW - 16, 23, eh ? cfg.accentWithAlpha(0x3E) : cfg.accentWithAlpha(0x22), accent);
        String el = "Edit HUD Layout";
        Gfx.text(c, tr, el, px + 8 + (sbW - 16 - tr.getWidth(el)) / 2, ey + 8, TEXT, false);
        hits.add(new Hit(px + 8, ey, sbW - 16, 23, () -> MinecraftClient.getInstance().setScreen(new HudEditorScreen(this))));

        // Main panel area
        int cx0 = px + sbW + 10, cw0 = pw - sbW - 20;
        if (searchable) drawSearch(c, tr, cx0, cw0, mx, my, accent);

        if (tab == Tab.MODS) drawMods(c, tr, cx0, cw0, mx, my, accent);
        else if (tab == Tab.KEYBINDS) {
            try {
                keys.draw(c, cx0, py + 64, cw0, ph - 64 - 10, mx, my, search.text.toString(),
                        (hx, hy, hw, hh, a) -> hits.add(new Hit(hx, hy, hw, hh, a)));
            } catch (Throwable t) {
                String msg = Chat.brief(t);
                if (!msg.equals(lastKeybindError)) {
                    lastKeybindError = msg;
                    SoloClient.LOG.error("Keybind Manager error", t);
                }
                int ey2 = py + 68;
                Gfx.text(c, tr, "The Keybind Manager hit an error on this Minecraft version:", cx0, ey2, 0xFFFB7185, false);
                int yy = ey2 + 14;
                for (OrderedText line : tr.wrapLines(Text.literal(msg), cw0)) {
                    Gfx.text(c, tr, line, cx0, yy, TEXT, false);
                    yy += 11;
                }
                Gfx.text(c, tr, "Details are in the game log. Everything else still works.", cx0, yy + 6, MUTED, false);
            }
        } else {
            drawSettings(c, tr, cx0, cw0, mx, my, accent);
        }
    }

    private void drawSearch(DrawContext c, TextRenderer tr, int x, int w, int mx, int my, int accent) {
        int y = py + 39, h = 19;
        Hud.glassPanel(c, x, y, w, h, 0xE60A0A0C, searchFocused ? accent : BORDER);
        String t = search.text.toString();
        if (t.isEmpty() && !searchFocused) {
            Gfx.text(c, tr, "Search modules & binds...", x + 8, y + 6, DIM, false);
        } else {
            boolean caret = searchFocused && (System.currentTimeMillis() / 500) % 2 == 0;
            Gfx.text(c, tr, t + (caret ? "_" : ""), x + 8, y + 6, TEXT, false);
        }
        hits.add(new Hit(x, y, w - (t.isEmpty() ? 0 : 20), h, () -> searchFocused = true));
        if (!t.isEmpty()) {
            int clx = x + w - 18;
            boolean chov = mx >= clx && mx < x + w && my >= y && my < y + h;
            Gfx.text(c, tr, "x", clx + 6, y + 6, chov ? TEXT : MUTED, false);
            hits.add(new Hit(clx, y, 18, h, () -> {
                search.text.setLength(0);
                scrollRows = 0;
            }));
        }
    }

    private int tabButton(DrawContext c, int x, int y, String label, Tab t, int mx, int my, int accent) {
        TextRenderer tr = Hud.tr();
        int w = tr.getWidth(label) + 20;
        boolean on = tab == t;
        boolean hov = mx >= x && mx < x + w && my >= y && my < y + 18;
        if (on) {
            Hud.glassPanel(c, x, y, w, 18, Config.get().accentWithAlpha(0x2C), accent);
            c.fill(x + 4, y + 16, x + w - 4, y + 17, accent);
        } else if (hov) {
            Hud.glassPanel(c, x, y, w, 18, cardHoverCol(), BORDER);
        }
        Gfx.text(c, tr, label, x + 10, y + 5, on ? TEXT : MUTED, false);
        hits.add(new Hit(x, y, w, 18, () -> { tab = t; scrollRows = 0; }));
        return x + w + 5;
    }

    private void drawMods(DrawContext c, TextRenderer tr, int gx, int gw, int mx, int my, int accent) {
        int gy = py + 64, gh = ph - 64 - 12;
        int cols = gw >= 360 ? 3 : 2;
        int gap = 8;
        int cw = (gw - gap * (cols - 1)) / cols;
        int chh = 56;
        List<Module> list = visible();
        int rows = (list.size() + cols - 1) / cols;
        int visRows = Math.max(1, (gh + gap) / (chh + gap));
        scrollRows = Math.max(0, Math.min(scrollRows, Math.max(0, rows - visRows)));
        for (int i = 0; i < list.size(); i++) {
            int row = i / cols - scrollRows;
            if (row < 0 || row >= visRows) continue;
            Module m = list.get(i);
            int x = gx + (i % cols) * (cw + gap);
            int y = gy + row * (chh + gap);
            boolean action = m instanceof ActionModule;
            boolean on = !action && m.isEnabled();
            boolean hov = mx >= x && mx < x + cw && my >= y && my < y + chh;
            int bg = hov ? cardHoverCol() : cardCol();
            int border = on ? Config.get().accentWithAlpha(0x66) : (hov ? 0x38FFFFFF : BORDER);
            Hud.glassPanel(c, x, y, cw, chh, bg, border);
            if (on) c.fill(x + 2, y + 1, x + cw - 2, y + 2, Config.get().accentWithAlpha(0x50));

            Gfx.text(c, tr, m.name, x + 8, y + 7, on ? TEXT : 0xFFD6DEE8, false);
            List<OrderedText> lines = tr.wrapLines(Text.literal(m.description), cw - 16);
            for (int l = 0; l < Math.min(2, lines.size()); l++) {
                Gfx.text(c, tr, lines.get(l), x + 8, y + 20 + l * 10, MUTED, false);
            }

            int tw = 22, th = 10, tx2 = x + cw - tw - 8, ty = y + 7;
            if (action) {
                String actionLabel = "RUN";
                int aw = tr.getWidth(actionLabel) + 10;
                Hud.glassPanel(c, tx2 - aw + tw, ty - 1, aw, th + 2, Config.get().accentWithAlpha(0x36), accent);
                Gfx.text(c, tr, actionLabel, tx2 - aw + tw + 5, ty + 1, accent, false);
            } else {
                Hud.round(c, tx2, ty, tw, th, on ? accent : 0xFF26262A);
                int kx = on ? tx2 + tw - th + 1 : tx2 + 1;
                Hud.round(c, kx, ty + 1, th - 2, th - 2, on ? Config.get().onAccentColor() : 0xFFF2F2F2);
            }

            boolean fav = Config.get().favourites.contains(m.id);
            Gfx.text(c, tr, fav ? "★" : "☆", x + 8, y + chh - 13, fav ? 0xFFFBBF24 : DIM, false);
            String catTag = m.category.toUpperCase();
            Gfx.text(c, tr, catTag, x + cw - 8 - tr.getWidth(catTag), y + chh - 13, DIM, false);

            final Module mod = m;
            hits.add(new Hit(x, y, cw, chh, () -> {
                if (mod instanceof ActionModule actionModule) actionModule.run(MinecraftClient.getInstance());
                else {
                    mod.setEnabled(!mod.isEnabled());
                    Config.save();
                }
            }));
            hits.add(new Hit(x, y + chh - 16, 20, 16, () -> {
                if (!Config.get().favourites.remove(mod.id)) Config.get().favourites.add(mod.id);
                Config.save();
            }));
        }
        if (list.isEmpty()) {
            String s = category.equals("Favourites") ? "Click the star on a module to pin it here." : "No modules match your search.";
            Gfx.text(c, tr, s, gx + 8, gy + 8, MUTED, false);
        } else if (rows > visRows) {
            String s = "Scroll " + (scrollRows + 1) + "/" + (rows - visRows + 1);
            Gfx.text(c, tr, s, gx + gw - tr.getWidth(s), py + ph - 11, DIM, false);
        }
    }

    private void drawSettings(DrawContext c, TextRenderer tr, int x, int w, int mx, int my, int accent) {
        int viewTop = py + 40;
        int viewBottom = py + ph - 12;
        int viewH = viewBottom - viewTop;
        settingsClipTop = viewTop;
        settingsClipBottom = viewBottom;

        Config cfg = Config.get();
        int rowW = w - 6;

        settingsScroll = Math.max(0, Math.min(settingsScroll, settingsMaxScroll));

        c.enableScissor(x - 1, viewTop, x + w + 1, viewBottom);
        int startY = viewTop - settingsScroll;
        int y = startY;

        y = settingSection(c, tr, x, y, "APPEARANCE & HUD");
        y = settingRow(c, tr, x, y, rowW, "Menu scale", String.format("%.1fx", cfg.menuScale), mx, my,
                () -> { cfg.menuScale = Math.max(0.8f, Math.round((cfg.menuScale - 0.1f) * 10) / 10f); Config.save(); },
                () -> { cfg.menuScale = Math.min(2.5f, Math.round((cfg.menuScale + 0.1f) * 10) / 10f); Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "HUD scale", String.format("%.1fx", cfg.scale), mx, my,
                () -> { cfg.scale = Math.max(0.5f, Math.round((cfg.scale - 0.1f) * 10) / 10f); Config.save(); },
                () -> { cfg.scale = Math.min(2.0f, Math.round((cfg.scale + 0.1f) * 10) / 10f); Config.save(); });
        int nmt = Config.MENU_THEME_NAMES.length;
        y = settingRow(c, tr, x, y, rowW, "Client menu theme", Config.MENU_THEME_NAMES[cfg.menuTheme], mx, my,
                () -> { cfg.menuTheme = (cfg.menuTheme + nmt - 1) % nmt; Config.save(); },
                () -> { cfg.menuTheme = (cfg.menuTheme + 1) % nmt; Config.save(); });
        y = settingAccentRow(c, tr, x, y, rowW, mx, my, accent);
        y = settingGlowRow(c, tr, x, y, rowW, mx, my);
        y = settingToggle(c, tr, x, y, rowW, "OLED Glass HUD style", cfg.glassHud, accent,
                () -> { cfg.glassHud = !cfg.glassHud; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "HUD accent bar", cfg.hudAccentBar, accent,
                () -> { cfg.hudAccentBar = !cfg.hudAccentBar; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "HUD background", cfg.background, accent,
                () -> { cfg.background = !cfg.background; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Text drop shadow", cfg.shadow, accent,
                () -> { cfg.shadow = !cfg.shadow; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Dynamic status colors", cfg.dynamicColors, accent,
                () -> { cfg.dynamicColors = !cfg.dynamicColors; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "CPS peak & click flash", cfg.cpsPeak, accent,
                () -> { cfg.cpsPeak = !cfg.cpsPeak; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Smooth keystroke animation", cfg.smoothKeystrokes, accent,
                () -> { cfg.smoothKeystrokes = !cfg.smoothKeystrokes; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Armor % instead of points", cfg.armorPercent, accent,
                () -> { cfg.armorPercent = !cfg.armorPercent; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Potion duration bars", cfg.potionBars, accent,
                () -> { cfg.potionBars = !cfg.potionBars; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Coords Nether/Overworld sync", cfg.coordsPortal, accent,
                () -> { cfg.coordsPortal = !cfg.coordsPortal; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "3D Waypoint marker in world", cfg.waypointWorldMarker, accent,
                () -> { cfg.waypointWorldMarker = !cfg.waypointWorldMarker; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "24-hour clock format", cfg.clock24h, accent,
                () -> { cfg.clock24h = !cfg.clock24h; Config.save(); });

        y = settingSection(c, tr, x, y + 2, "EDITOR & CROSSHAIR");
        y = settingToggle(c, tr, x, y, rowW, "HUD editor snap grid (4px)", cfg.snapToGrid, accent,
                () -> { cfg.snapToGrid = !cfg.snapToGrid; Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Zoom magnification", cfg.zoomLevel + "x", mx, my,
                () -> { cfg.zoomLevel = Math.max(2, cfg.zoomLevel - 1); Config.save(); },
                () -> { cfg.zoomLevel = Math.min(10, cfg.zoomLevel + 1); Config.save(); });
        int ns = Features.CROSS_STYLES.length, nc = Features.CROSS_COLORS.length;
        y = settingRow(c, tr, x, y, rowW, "Crosshair shape", Features.CROSS_STYLES[cfg.crossStyle], mx, my,
                () -> { cfg.crossStyle = (cfg.crossStyle + ns - 1) % ns; Config.save(); },
                () -> { cfg.crossStyle = (cfg.crossStyle + 1) % ns; Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Crosshair colour", Features.CROSS_COLORS[cfg.crossColor], mx, my,
                () -> { cfg.crossColor = (cfg.crossColor + nc - 1) % nc; Config.save(); },
                () -> { cfg.crossColor = (cfg.crossColor + 1) % nc; Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Crosshair size", String.valueOf(cfg.crossSize), mx, my,
                () -> { cfg.crossSize = Math.max(2, cfg.crossSize - 1); Config.save(); },
                () -> { cfg.crossSize = Math.min(14, cfg.crossSize + 1); Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Crosshair reach & hit markers", cfg.crosshairReach, accent,
                () -> { cfg.crosshairReach = !cfg.crosshairReach; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Free Look toggle mode", cfg.freelookToggle, accent,
                () -> { cfg.freelookToggle = !cfg.freelookToggle; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Quick Perspective front view", cfg.perspectiveFront, accent,
                () -> { cfg.perspectiveFront = !cfg.perspectiveFront; Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Fullbright strength", cfg.fullbrightLevel + "x", mx, my,
                () -> { cfg.fullbrightLevel = Math.max(4, cfg.fullbrightLevel - 4); Config.save(); },
                () -> { cfg.fullbrightLevel = Math.min(16, cfg.fullbrightLevel + 4); Config.save(); });

        y = settingSection(c, tr, x, y + 2, "WORLD & PVP TWEAKS");
        int nt = Config.TIME_MODES.length, nw = Config.WEATHER_MODES.length;
        y = settingRow(c, tr, x, y, rowW, "Time changer mode", Config.TIME_MODES[cfg.timeMode], mx, my,
                () -> { cfg.timeMode = (cfg.timeMode + nt - 1) % nt; setModule("timechanger", cfg.timeMode > 0); Config.save(); },
                () -> { cfg.timeMode = (cfg.timeMode + 1) % nt; setModule("timechanger", cfg.timeMode > 0); Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Weather changer mode", Config.WEATHER_MODES[cfg.weatherMode], mx, my,
                () -> { cfg.weatherMode = (cfg.weatherMode + nw - 1) % nw; setModule("weatherchanger", cfg.weatherMode > 0); Config.save(); },
                () -> { cfg.weatherMode = (cfg.weatherMode + 1) % nw; setModule("weatherchanger", cfg.weatherMode > 0); Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Low fire offset", String.format("%.2f", cfg.fireOffset), mx, my,
                () -> { cfg.fireOffset = Math.max(0.08f, Math.round((cfg.fireOffset - 0.04f) * 100) / 100f); Config.save(); },
                () -> { cfg.fireOffset = Math.min(0.52f, Math.round((cfg.fireOffset + 0.04f) * 100) / 100f); Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Low fire height scale", Math.round(cfg.fireScale * 100) + "%", mx, my,
                () -> { cfg.fireScale = Math.max(0.55f, Math.round((cfg.fireScale - 0.05f) * 100) / 100f); Config.save(); },
                () -> { cfg.fireScale = Math.min(1.00f, Math.round((cfg.fireScale + 0.05f) * 100) / 100f); Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Hide fire with Fire Resistance", cfg.hideFireWithRes, accent,
                () -> { cfg.hideFireWithRes = !cfg.hideFireWithRes; Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Low shield offset", String.format("%.2f", cfg.shieldOffset), mx, my,
                () -> { cfg.shieldOffset = Math.max(0.05f, Math.round((cfg.shieldOffset - 0.03f) * 100) / 100f); Config.save(); },
                () -> { cfg.shieldOffset = Math.min(0.42f, Math.round((cfg.shieldOffset + 0.03f) * 100) / 100f); Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Low shield scale", Math.round(cfg.shieldScale * 100) + "%", mx, my,
                () -> { cfg.shieldScale = Math.max(0.65f, Math.round((cfg.shieldScale - 0.05f) * 100) / 100f); Config.save(); },
                () -> { cfg.shieldScale = Math.min(1.00f, Math.round((cfg.shieldScale + 0.05f) * 100) / 100f); Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Keep shield low while blocking", cfg.shieldKeepLowBlocking, accent,
                () -> { cfg.shieldKeepLowBlocking = !cfg.shieldKeepLowBlocking; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Unlock Toggle Sneak when flying", cfg.sneakFlyUnlock, accent,
                () -> { cfg.sneakFlyUnlock = !cfg.sneakFlyUnlock; Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Hurt cam shake intensity", Math.round(cfg.hurtCamIntensity * 100) + "%", mx, my,
                () -> { cfg.hurtCamIntensity = Math.max(0.0f, Math.round((cfg.hurtCamIntensity - 0.10f) * 100) / 100f); Config.save(); },
                () -> { cfg.hurtCamIntensity = Math.min(1.0f, Math.round((cfg.hurtCamIntensity + 0.10f) * 100) / 100f); Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Hide scoreboard numbers", cfg.hideScoreNumbers, accent,
                () -> { cfg.hideScoreNumbers = !cfg.hideScoreNumbers; if (cfg.hideScoreNumbers) setModule("scoreboardtweaks", true); Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Hide scoreboard sidebar", cfg.hideScoreboard, accent,
                () -> { cfg.hideScoreboard = !cfg.hideScoreboard; if (cfg.hideScoreboard) setModule("scoreboardtweaks", true); Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Scoreboard scale", Math.round(cfg.scoreboardScale * 100) + "%", mx, my,
                () -> { cfg.scoreboardScale = Math.max(0.60f, Math.round((cfg.scoreboardScale - 0.05f) * 100) / 100f); setModule("scoreboardtweaks", true); Config.save(); },
                () -> { cfg.scoreboardScale = Math.min(1.30f, Math.round((cfg.scoreboardScale + 0.05f) * 100) / 100f); setModule("scoreboardtweaks", true); Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Scoreboard Y offset", (cfg.scoreboardOffsetY >= 0 ? "+" : "") + cfg.scoreboardOffsetY + "px", mx, my,
                () -> { cfg.scoreboardOffsetY = Math.max(-80, cfg.scoreboardOffsetY - 8); setModule("scoreboardtweaks", true); Config.save(); },
                () -> { cfg.scoreboardOffsetY = Math.min(80, cfg.scoreboardOffsetY + 8); setModule("scoreboardtweaks", true); Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Hide bossbar overlay", cfg.hideBossbar, accent,
                () -> { cfg.hideBossbar = !cfg.hideBossbar; if (cfg.hideBossbar) setModule("bossbartweaks", true); Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Bossbar scale", Math.round(cfg.bossbarScale * 100) + "%", mx, my,
                () -> { cfg.bossbarScale = Math.max(0.55f, Math.round((cfg.bossbarScale - 0.05f) * 100) / 100f); setModule("bossbartweaks", true); Config.save(); },
                () -> { cfg.bossbarScale = Math.min(1.15f, Math.round((cfg.bossbarScale + 0.05f) * 100) / 100f); setModule("bossbartweaks", true); Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Bossbar Y offset", (cfg.bossbarOffsetY >= 0 ? "+" : "") + cfg.bossbarOffsetY + "px", mx, my,
                () -> { cfg.bossbarOffsetY = Math.max(-8, cfg.bossbarOffsetY - 4); setModule("bossbartweaks", true); Config.save(); },
                () -> { cfg.bossbarOffsetY = Math.min(48, cfg.bossbarOffsetY + 4); setModule("bossbartweaks", true); Config.save(); });

        Gfx.text(c, tr, "Tip: Scroll down for more settings. Change menu key in Keybinds.", x + 2, y + 2, DIM, false);
        c.disableScissor();

        int totalH = (y + 18) - startY;
        settingsMaxScroll = Math.max(0, totalH - viewH);
        settingsScroll = Math.min(settingsScroll, settingsMaxScroll);

        if (settingsMaxScroll > 0) {
            int trackX = x + w - 3;
            c.fill(trackX, viewTop + 2, trackX + 2, viewBottom - 2, 0x18FFFFFF);
            int thumbH = Math.max(24, viewH * viewH / (viewH + settingsMaxScroll));
            int thumbY = viewTop + 2 + (viewH - 4 - thumbH) * settingsScroll / settingsMaxScroll;
            c.fill(trackX, thumbY, trackX + 2, thumbY + thumbH, Config.get().accentWithAlpha(0xCC));
        }
    }

    private int settingSection(DrawContext c, TextRenderer tr, int x, int y, String title) {
        if (y + 14 > settingsClipTop && y < settingsClipBottom) {
            Gfx.text(c, tr, title, x + 2, y + 4, DIM, false);
        }
        return y + 16;
    }

    private int settingAccentRow(DrawContext c, TextRenderer tr, int x, int y, int w, int mx, int my, int accent) {
        Config cfg = Config.get();
        if (y + 24 > settingsClipTop && y < settingsClipBottom) {
            Hud.glassPanel(c, x, y, w, 24, cardCol(), BORDER);
            Gfx.text(c, tr, "Element color", x + 10, y + 8, TEXT, false);
            int sx = x + w - 10 - Config.ACCENTS.length * 16 - tr.getWidth(Config.ACCENT_NAMES[cfg.accent]) - 10;
            Gfx.text(c, tr, Config.ACCENT_NAMES[cfg.accent], sx, y + 8, accent, false);
            int dotX = x + w - 8 - Config.ACCENTS.length * 16;
            for (int i = 0; i < Config.ACCENTS.length; i++) {
                boolean active = i == cfg.accent;
                Hud.round(c, dotX, y + 5, 13, 14, Config.ACCENTS[i]);
                if (active) Hud.roundBorder(c, dotX - 1, y + 4, 15, 16, 0xFFFFFFFF);
                final int idx = i;
                addClippedHit(dotX, y + 5, 13, 14, () -> { cfg.accent = idx; Config.save(); });
                dotX += 16;
            }
        }
        return y + 28;
    }

    private int settingGlowRow(DrawContext c, TextRenderer tr, int x, int y, int w, int mx, int my) {
        Config cfg = Config.get();
        int glow = cfg.glassGlowColor();
        if (y + 24 > settingsClipTop && y < settingsClipBottom) {
            Hud.glassPanel(c, x, y, w, 24, cardCol(), BORDER);
            Gfx.text(c, tr, "Glass rim glow", x + 10, y + 8, TEXT, false);
            int sx = x + w - 10 - Config.GLOW_COLORS.length * 16 - tr.getWidth(Config.GLOW_NAMES[cfg.glassGlow]) - 10;
            Gfx.text(c, tr, Config.GLOW_NAMES[cfg.glassGlow], sx, y + 8, glow, false);
            int dotX = x + w - 8 - Config.GLOW_COLORS.length * 16;
            for (int i = 0; i < Config.GLOW_COLORS.length; i++) {
                boolean active = i == cfg.glassGlow;
                Hud.round(c, dotX, y + 5, 13, 14, Config.GLOW_COLORS[i]);
                if (active) Hud.roundBorder(c, dotX - 1, y + 4, 15, 16, 0xFFFFFFFF);
                final int idx = i;
                addClippedHit(dotX, y + 5, 13, 14, () -> { cfg.glassGlow = idx; Config.save(); });
                dotX += 16;
            }
        }
        return y + 28;
    }

    private void addClippedHit(int x, int y, int w, int h, Runnable action) {
        int top = Math.max(y, settingsClipTop);
        int bot = Math.min(y + h, settingsClipBottom);
        if (bot > top) hits.add(new Hit(x, top, w, bot - top, action));
    }

    private int settingRow(DrawContext c, TextRenderer tr, int x, int y, int w, String label, String value, int mx, int my, Runnable minus, Runnable plus) {
        if (y + 24 > settingsClipTop && y < settingsClipBottom) {
            Hud.glassPanel(c, x, y, w, 24, cardCol(), BORDER);
            Gfx.text(c, tr, label, x + 10, y + 8, TEXT, false);
            int bx = x + w - 110;
            smallButton(c, tr, bx, y + 3, "-", mx, my, minus);
            Gfx.text(c, tr, value, bx + 18 + (60 - tr.getWidth(value)) / 2, y + 8, TEXT, false);
            smallButton(c, tr, bx + 84, y + 3, "+", mx, my, plus);
        }
        return y + 28;
    }

    private void smallButton(DrawContext c, TextRenderer tr, int x, int y, String s, int mx, int my, Runnable a) {
        boolean hov = mx >= x && mx < x + 18 && my >= y && my < y + 18 && my >= settingsClipTop && my < settingsClipBottom;
        Hud.glassPanel(c, x, y, 18, 18, hov ? cardHoverCol() : 0xCC161618, hov ? Config.get().accentColor() : BORDER);
        Gfx.text(c, tr, s, x + (18 - tr.getWidth(s)) / 2, y + 5, TEXT, false);
        addClippedHit(x, y, 18, 18, a);
    }

    private int settingToggle(DrawContext c, TextRenderer tr, int x, int y, int w, String label, boolean on, int accent, Runnable a) {
        if (y + 24 > settingsClipTop && y < settingsClipBottom) {
            Hud.glassPanel(c, x, y, w, 24, cardCol(), on ? Config.get().accentWithAlpha(0x45) : BORDER);
            Gfx.text(c, tr, label, x + 10, y + 8, TEXT, false);
            int tw = 22, th = 10, tx = x + w - tw - 10, ty = y + 7;
            Hud.round(c, tx, ty, tw, th, on ? accent : 0xFF26262A);
            int kx = on ? tx + tw - th + 1 : tx + 1;
            Hud.round(c, kx, ty + 1, th - 2, th - 2, on ? Config.get().onAccentColor() : 0xFFF2F2F2);
            addClippedHit(x, y, w, 24, a);
        }
        return y + 28;
    }

    private static void drawBrandCrest(DrawContext c, int x, int y, int accent) {
        Hud.glassPanel(c, x, y, 18, 18, 0xE6050506, accent);
        // Twin-wing diamond crystal crest (matches new SM Craft icon, no letter)
        c.fill(x + 7, y + 3, x + 11, y + 5, 0xFFE0F7FF); // top crown
        c.fill(x + 3, y + 6, x + 6, y + 12, accent);     // left wing
        c.fill(x + 4, y + 12, x + 7, y + 15, accent);
        c.fill(x + 12, y + 6, x + 15, y + 12, 0xFF3B82F6); // right wing
        c.fill(x + 11, y + 12, x + 14, y + 15, 0xFF6366F1);
        // Center crystal gem
        c.fill(x + 8, y + 7, x + 10, y + 12, 0xFFFFFFFF);
        c.fill(x + 7, y + 8, x + 11, y + 11, 0xFF67E8F9);
    }

    private static void setModule(String id, boolean on) {
        for (Module m : Modules.ALL) {
            if (m.id.equals(id)) {
                m.setEnabled(on);
                return;
            }
        }
    }

    public boolean mouseScrolled(double mx, double my, double vertical) {
        int step = vertical > 0 ? -1 : 1;
        if (tab == Tab.KEYBINDS) {
            keys.scroll(vertical);
            return true;
        }
        if (tab == Tab.MODS) {
            scrollRows += step;
            return true;
        }
        if (tab == Tab.SETTINGS) {
            settingsScroll = Math.max(0, Math.min(settingsMaxScroll, settingsScroll + step * 24));
            return true;
        }
        return false;
    }

    public boolean mouseScrolled(double mx, double my, double horizontal, double vertical) {
        return mouseScrolled(mx, my, vertical);
    }

    @Override
    public void close() {
        Input.sticky(false);
        Config.save();
        super.close();
    }
}
