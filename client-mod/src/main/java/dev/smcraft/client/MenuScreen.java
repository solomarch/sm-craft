package dev.smcraft.client;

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
 * SM Craft Obsidian / OLED Liquid Glass studio menu:
 * top-notch brand pill, left glass rail, searchable module grid,
 * per-module inline config drawer, keybind manager, settings, and profiles.
 */
public class MenuScreen extends Screen {
    private static final int BASE_W = 652, BASE_H = 392;
    private static final int RAIL_W = 92;
    private static final int DRAWER_W = 198;
    private static final int BORDER = Config.MENU_HAIRLINE;
    private static final int TEXT = 0xFFF2F2F2;
    private static final int MUTED = 0xFFA3A3A8;
    private static final int DIM = 0xFF6B6B73;

    private static int bgCol() { return Config.MENU_BG; }
    private static int sidebarCol() { return Config.MENU_SIDEBAR; }
    private static int cardCol() { return Config.MENU_CARD; }
    private static int cardHoverCol() { return Config.MENU_CARD_HOVER; }

    private enum Tab { MODS, KEYBINDS, SETTINGS, PROFILES }

    private Tab tab = Tab.MODS;
    private String category = "All";
    private final Input.Typing search = new Input.Typing();
    private boolean searchFocused;
    private final Input.Typing profileName = new Input.Typing();
    private boolean profileNameFocused;
    private final Input.Typing renameInput = new Input.Typing();
    private int renameIndex = -1;
    private int px, py, pw, ph;
    private int scrollRows;
    private int settingsScroll, settingsMaxScroll;
    private int profilesScroll, profilesMaxScroll;
    private int settingsClipTop, settingsClipBottom;
    private int drawerScroll, drawerMaxScroll;
    private int drawerClipTop, drawerClipBottom;
    private Module configMod;

    private final KeybindPanel keys = new KeybindPanel();
    private final Input.Edge mouse;
    private final Input.Edge rightMouse;
    private final Input.Edge shift;
    private final Input.Edge ctrlF;
    private boolean failed;
    private String lastKeybindError = "";
    private String statusBanner = "";
    private long statusBannerUntil;

    private record Hit(int x, int y, int w, int h, Runnable action) {
        boolean in(double mx, double my) { return mx >= x && mx < x + w && my >= y && my < y + h; }
    }
    private final List<Hit> hits = new ArrayList<>();
    private final List<Hit> rightHits = new ArrayList<>();

    public MenuScreen() {
        super(Text.literal("SM Craft Client"));
        Input.beginScreen();
        mouse = new Input.Edge(Input.mouseDown(0));
        rightMouse = new Input.Edge(Input.mouseDown(1));
        shift = new Input.Edge(Input.keyDown(GLFW.GLFW_KEY_RIGHT_SHIFT));
        ctrlF = new Input.Edge(isCtrlFDown());
    }

    private static boolean isCtrlFDown() {
        boolean ctrl = Input.keyDown(GLFW.GLFW_KEY_LEFT_CONTROL) || Input.keyDown(GLFW.GLFW_KEY_RIGHT_CONTROL);
        return ctrl && Input.keyDown(GLFW.GLFW_KEY_F);
    }

    @Override
    public boolean shouldPause() {
        return false;
    }

    @Override
    public boolean shouldCloseOnEsc() {
        if (keys.isListening()) return false;
        if (configMod != null) {
            configMod = null;
            drawerScroll = 0;
            return false;
        }
        if (searchFocused) {
            searchFocused = false;
            return false;
        }
        return true;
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

        if (shift.rising(Input.keyDown(GLFW.GLFW_KEY_RIGHT_SHIFT)) && !keys.isListening()) {
            close();
            return;
        }
        if (ctrlF.rising(isCtrlFDown()) && !keys.isListening()) {
            if (tab != Tab.MODS && tab != Tab.KEYBINDS) tab = Tab.MODS;
            searchFocused = true;
            search.sync();
        }
        boolean searchable = tab == Tab.MODS || tab == Tab.KEYBINDS;
        boolean clicked = mouse.rising(Input.mouseDown(0));
        boolean rClicked = rightMouse.rising(Input.mouseDown(1));
        if (searchFocused && searchable && !keys.isListening()) {
            if (search.update()) scrollRows = 0;
        }

        super.render(c, rawX, rawY, delta);
        c.fillGradient(0, 0, width, height, 0x1A000000, 0x38000000);

        hits.clear();
        rightHits.clear();
        Gfx.pushScale(c, s);
        try {
            drawMenu(c, mx, my);
        } finally {
            Gfx.pop(c);
        }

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
        } else if (rClicked) {
            for (int i = rightHits.size() - 1; i >= 0; i--) {
                Hit h = rightHits.get(i);
                if (h.in(mx, my)) {
                    h.action.run();
                    break;
                }
            }
        }
    }

    private void drawMenu(DrawContext c, int mx, int my) {
        TextRenderer tr = Hud.tr();
        Config cfg = Config.get();
        int accent = cfg.accentColor();
        boolean searchable = tab == Tab.MODS || tab == Tab.KEYBINDS;

        // Outer Obsidian / OLED Liquid Glass frame
        Hud.glassPanel(c, px, py, pw, ph, bgCol(), cfg.glassGlowWithAlpha(0x2E));

        // Left Glass Rail
        int rx = px + 6, ry = py + 6, rh = ph - 12;
        Hud.glassPanel(c, rx, ry, RAIL_W, rh, sidebarCol(), BORDER);
        drawRail(c, tr, rx, ry, RAIL_W, rh, mx, my, accent);

        // Main content area to the right of the rail
        int cx0 = rx + RAIL_W + 10;
        int cw0 = (px + pw - 10) - cx0;

        // Top-Notch Brand Pill + Search + Close
        int notchY = py + 8, notchH = 22;
        String profName = cfg.activeProfile == null || cfg.activeProfile.isEmpty() ? "Custom" : cfg.activeProfile;
        int profW = tr.getWidth(profName) + 12;
        int hudBtnW = 58;
        int notchW = 18 + 6 + tr.getWidth("SM CRAFT") + 8 + profW + 6 + hudBtnW + 12;
        int notchX = cx0;
        Hud.glassPanel(c, notchX, notchY, notchW, notchH, 0xEA060608, cfg.glassGlowWithAlpha(0x40));
        if (!Gfx.drawLogo(c, notchX + 6, notchY + 3, 16)) {
            drawBrandCrest(c, notchX + 6, notchY + 3, accent);
        }
        Gfx.text(c, tr, "SM CRAFT", notchX + 26, notchY + 7, TEXT, false);

        int pPillX = notchX + 26 + tr.getWidth("SM CRAFT") + 7;
        Hud.glassPanel(c, pPillX, notchY + 3, profW, 16, cfg.accentWithAlpha(0x24), cfg.accentWithAlpha(0x70));
        Gfx.text(c, tr, profName, pPillX + 6, notchY + 7, accent, false);
        hits.add(new Hit(pPillX, notchY + 3, profW, 16, () -> { tab = Tab.PROFILES; configMod = null; }));

        int ehX = pPillX + profW + 5;
        boolean ehHov = mx >= ehX && mx < ehX + hudBtnW && my >= notchY + 3 && my < notchY + 19;
        Hud.glassPanel(c, ehX, notchY + 3, hudBtnW, 16, ehHov ? cfg.accentWithAlpha(0x42) : cardCol(), ehHov ? accent : BORDER);
        Gfx.text(c, tr, "Edit HUD", ehX + (hudBtnW - tr.getWidth("Edit HUD")) / 2, notchY + 7, ehHov ? TEXT : MUTED, false);
        hits.add(new Hit(ehX, notchY + 3, hudBtnW, 16, () -> MinecraftClient.getInstance().setScreen(new HudEditorScreen(this))));

        if (!statusBanner.isEmpty() && System.currentTimeMillis() < statusBannerUntil) {
            int bw = tr.getWidth(statusBanner) + 12;
            int bx = notchX + notchW + 6;
            if (bx + bw < px + pw - 160) {
                Hud.glassPanel(c, bx, notchY + 3, bw, 16, cfg.accentWithAlpha(0x2A), accent);
                Gfx.text(c, tr, statusBanner, bx + 6, notchY + 7, accent, false);
            }
        }

        int closeX = px + pw - 26;
        boolean closeHov = mx >= closeX && mx < closeX + 18 && my >= notchY + 2 && my < notchY + 20;
        Hud.glassPanel(c, closeX, notchY + 2, 18, 18, closeHov ? 0x55FB7185 : cardCol(), closeHov ? 0xFFFB7185 : BORDER);
        Gfx.text(c, tr, "x", closeX + 6, notchY + 6, closeHov ? 0xFFFFFFFF : MUTED, false);
        hits.add(new Hit(closeX, notchY + 2, 18, 18, this::close));

        if (searchable) {
            int sw = Math.min(132, Math.max(90, closeX - (notchX + notchW) - 12));
            drawSearch(c, tr, closeX - sw - 6, notchY + 2, sw, mx, my, accent);
        }

        int bodyY = py + 38;
        int bodyH = ph - 46;

        if (tab == Tab.MODS) {
            drawModsTab(c, tr, cx0, bodyY, cw0, bodyH, mx, my, accent);
        } else if (tab == Tab.KEYBINDS) {
            try {
                keys.draw(c, cx0, bodyY, cw0, bodyH, mx, my, search.text.toString(),
                        (hx, hy, hw, hh, a) -> hits.add(new Hit(hx, hy, hw, hh, a)));
            } catch (Throwable t) {
                String msg = Chat.brief(t);
                if (!msg.equals(lastKeybindError)) {
                    lastKeybindError = msg;
                    SoloClient.LOG.error("Keybind Manager error", t);
                }
                Gfx.text(c, tr, "Keybind Manager hit an error on this version:", cx0, bodyY + 10, 0xFFFB7185, false);
                int yy = bodyY + 24;
                for (OrderedText line : tr.wrapLines(Text.literal(msg), cw0)) {
                    Gfx.text(c, tr, line, cx0, yy, TEXT, false);
                    yy += 11;
                }
            }
        } else if (tab == Tab.SETTINGS) {
            drawSettings(c, tr, cx0, bodyY, cw0, bodyH, mx, my, accent);
        } else {
            drawProfilesTab(c, tr, cx0, bodyY, cw0, bodyH, mx, my, accent);
        }
    }

    private void drawRail(DrawContext c, TextRenderer tr, int rx, int ry, int rw, int rh, int mx, int my, int accent) {
        // Brand badge at top of rail
        int lx = rx + (rw - 24) / 2, ly = ry + 10;
        Hud.glassPanel(c, lx, ly, 24, 24, 0xEA050506, Config.get().accentWithAlpha(0x66));
        if (!Gfx.drawLogo(c, lx + 4, ly + 4, 16)) {
            drawBrandCrest(c, lx + 3, ly + 3, accent);
        }
        String ver = "CLIENT";
        Gfx.text(c, tr, ver, rx + (rw - tr.getWidth(ver)) / 2, ly + 29, DIM, false);
        c.fill(rx + 10, ly + 42, rx + rw - 10, ly + 43, 0x16FFFFFF);

        int y = ly + 52;
        y = railItem(c, tr, rx + 7, y, rw - 14, "Mods", tab == Tab.MODS, mx, my, accent, () -> { tab = Tab.MODS; scrollRows = 0; });
        y = railItem(c, tr, rx + 7, y, rw - 14, "HUD", false, mx, my, accent, () -> MinecraftClient.getInstance().setScreen(new HudEditorScreen(this)));
        y = railItem(c, tr, rx + 7, y, rw - 14, "Keybinds", tab == Tab.KEYBINDS, mx, my, accent, () -> { tab = Tab.KEYBINDS; configMod = null; });
        y = railItem(c, tr, rx + 7, y, rw - 14, "Settings", tab == Tab.SETTINGS, mx, my, accent, () -> { tab = Tab.SETTINGS; configMod = null; });
        railItem(c, tr, rx + 7, y, rw - 14, "Profiles", tab == Tab.PROFILES, mx, my, accent, () -> { tab = Tab.PROFILES; configMod = null; });

        // Footer hint
        String hint = "RShift";
        Gfx.text(c, tr, hint, rx + (rw - tr.getWidth(hint)) / 2, ry + rh - 16, DIM, false);
    }

    private int railItem(DrawContext c, TextRenderer tr, int x, int y, int w, String label, boolean on, int mx, int my, int accent, Runnable action) {
        int h = 22;
        boolean hov = mx >= x && mx < x + w && my >= y && my < y + h;
        if (on) {
            Hud.glassPanel(c, x, y, w, h, Config.get().accentWithAlpha(0x2E), accent);
            c.fill(x + 2, y + 5, x + 4, y + h - 5, accent);
        } else if (hov) {
            Hud.glassPanel(c, x, y, w, h, cardHoverCol(), BORDER);
        } else {
            Hud.glassPanel(c, x, y, w, h, cardCol(), 0x10FFFFFF);
        }
        Gfx.text(c, tr, label, x + 10, y + 7, on ? TEXT : (hov ? TEXT : MUTED), false);
        hits.add(new Hit(x, y, w, h, action));
        return y + h + 6;
    }

    private void drawSearch(DrawContext c, TextRenderer tr, int x, int y, int w, int mx, int my, int accent) {
        int h = 18;
        Hud.glassPanel(c, x, y, w, h, 0xE608080A, searchFocused ? accent : BORDER);
        String t = search.text.toString();
        if (t.isEmpty() && !searchFocused) {
            Gfx.text(c, tr, "Search (Ctrl+F)", x + 7, y + 5, DIM, false);
        } else {
            boolean caret = searchFocused && (System.currentTimeMillis() / 500) % 2 == 0;
            String shown = tr.trimToWidth(t, Math.max(16, w - 26)) + (caret ? "_" : "");
            Gfx.text(c, tr, shown, x + 7, y + 5, TEXT, false);
        }
        hits.add(new Hit(x, y, w - (t.isEmpty() ? 0 : 16), h, () -> searchFocused = true));
        if (!t.isEmpty()) {
            int clx = x + w - 15;
            boolean chov = mx >= clx && mx < x + w && my >= y && my < y + h;
            Gfx.text(c, tr, "x", clx + 4, y + 5, chov ? TEXT : MUTED, false);
            hits.add(new Hit(clx, y, 15, h, () -> {
                search.text.setLength(0);
                scrollRows = 0;
            }));
        }
    }

    private void drawModsTab(DrawContext c, TextRenderer tr, int x, int y, int w, int h, int mx, int my, int accent) {
        Config cfg = Config.get();
        // Category pills row
        int catX = x, catY = y + 2;
        String[] cats = {"All", "Favourites", "HUD", "Visual", "Utility", "Performance"};
        String[] labels = {"All", "Favs", "HUD", "Visual", "Utility", "Perf"};
        for (int i = 0; i < cats.length; i++) {
            final String cat = cats[i];
            boolean on = category.equals(cat);
            int bw = tr.getWidth(labels[i]) + 14;
            boolean hov = mx >= catX && mx < catX + bw && my >= catY && my < catY + 18;
            Hud.glassPanel(c, catX, catY, bw, 18, on ? cfg.accentWithAlpha(0x2C) : (hov ? cardHoverCol() : cardCol()), on ? accent : BORDER);
            Gfx.text(c, tr, labels[i], catX + 7, catY + 5, on ? TEXT : MUTED, false);
            hits.add(new Hit(catX, catY, bw, 18, () -> { category = cat; scrollRows = 0; }));
            catX += bw + 5;
        }

        boolean drawerOpen = configMod != null;
        int gridW = drawerOpen ? (w - DRAWER_W - 8) : w;
        int gy = y + 26, gh = h - 28;
        int cols = drawerOpen ? 2 : 3;
        int gap = 7;
        int cw = (gridW - gap * (cols - 1)) / cols;
        int chh = 58;

        List<Module> list = visible();
        int rows = (list.size() + cols - 1) / cols;
        int visRows = Math.max(1, (gh + gap) / (chh + gap));
        scrollRows = Math.max(0, Math.min(scrollRows, Math.max(0, rows - visRows)));

        c.enableScissor(x - 1, gy, x + gridW + 1, gy + gh);
        for (int i = 0; i < list.size(); i++) {
            int row = i / cols - scrollRows;
            if (row < 0 || row >= visRows) continue;
            Module m = list.get(i);
            int mx0 = x + (i % cols) * (cw + gap);
            int my0 = gy + row * (chh + gap);
            boolean action = m instanceof ActionModule;
            boolean on = !action && m.isEnabled();
            boolean selected = m == configMod;
            boolean hov = mx >= mx0 && mx < mx0 + cw && my >= my0 && my < my0 + chh;
            int bg = hov ? cardHoverCol() : cardCol();
            int border = selected ? accent : (on ? cfg.accentWithAlpha(0x88) : (hov ? 0x38FFFFFF : BORDER));
            Hud.glassPanel(c, mx0, my0, cw, chh, bg, border);

            // Top-left star favourite
            boolean fav = cfg.favourites.contains(m.id);
            Gfx.text(c, tr, fav ? "â˜…" : "â˜†", mx0 + 7, my0 + 5, fav ? 0xFFFBBF24 : DIM, false);

            // Top-right 3-bar options button (font-independent, works across all MC versions)
            int optX = mx0 + cw - 19, optY = my0 + 4;
            boolean optHov = mx >= optX && mx < optX + 14 && my >= optY && my < optY + 12;
            int optCol = selected || optHov ? accent : DIM;
            c.fill(optX + 3, optY + 3, optX + 11, optY + 4, optCol);
            c.fill(optX + 3, optY + 6, optX + 11, optY + 7, optCol);
            c.fill(optX + 3, optY + 9, optX + 11, optY + 10, optCol);

            // Centered module title
            String title = m.name;
            if (tr.getWidth(title) > cw - 14) title = tr.trimToWidth(title, cw - 20) + "...";
            Gfx.text(c, tr, title, mx0 + (cw - tr.getWidth(title)) / 2, my0 + 18, on ? TEXT : 0xFFE2E8F0, false);

            // Bottom status pill
            int bw = cw - 20, bh = 15, bx = mx0 + 10, by = my0 + chh - bh - 6;
            if (action) {
                Hud.glassPanel(c, bx, by, bw, bh, cfg.accentWithAlpha(0x36), accent);
                String lbl = "RUN";
                Gfx.text(c, tr, lbl, bx + (bw - tr.getWidth(lbl)) / 2, by + 4, accent, false);
            } else {
                int pillBg = on ? cfg.accentWithAlpha(0x38) : 0xB80A0A0D;
                int pillBorder = on ? accent : 0x24FFFFFF;
                Hud.glassPanel(c, bx, by, bw, bh, pillBg, pillBorder);
                String lbl = on ? "ENABLED" : "DISABLED";
                Gfx.text(c, tr, lbl, bx + (bw - tr.getWidth(lbl)) / 2, by + 4, on ? TEXT : MUTED, false);
            }

            final Module mod = m;
            if (my0 >= gy && my0 + chh <= gy + gh) {
                hits.add(new Hit(mx0, my0, cw, chh, () -> {
                    if (mod instanceof ActionModule actionModule) actionModule.run(MinecraftClient.getInstance());
                    else {
                        mod.setEnabled(!mod.isEnabled());
                        Config.save();
                    }
                }));
                hits.add(new Hit(mx0, my0, 20, 16, () -> {
                    if (!Config.get().favourites.remove(mod.id)) Config.get().favourites.add(mod.id);
                    Config.save();
                }));
                hits.add(new Hit(optX - 2, optY - 1, 18, 15, () -> {
                    configMod = (configMod == mod) ? null : mod;
                    drawerScroll = 0;
                }));
                rightHits.add(new Hit(mx0, my0, cw, chh, () -> {
                    configMod = (configMod == mod) ? null : mod;
                    drawerScroll = 0;
                }));
            }
        }
        c.disableScissor();

        if (list.isEmpty()) {
            String s = category.equals("Favourites") ? "Click the star on a module to pin it here." : "No modules match your search.";
            Gfx.text(c, tr, s, x + 8, gy + 8, MUTED, false);
        } else if (rows > visRows) {
            String s = "Scroll " + (scrollRows + 1) + "/" + (rows - visRows + 1);
            Gfx.text(c, tr, s, x + gridW - tr.getWidth(s), py + ph - 14, DIM, false);
        }

        if (drawerOpen) {
            drawModuleDrawer(c, tr, x + gridW + 8, gy, DRAWER_W, gh, mx, my, accent);
        }
    }

    private void drawModuleDrawer(DrawContext c, TextRenderer tr, int dx, int dy, int dw, int dh, int mx, int my, int accent) {
        Module m = configMod;
        if (m == null) return;
        Config cfg = Config.get();
        Hud.glassPanel(c, dx, dy, dw, dh, sidebarCol(), cfg.glassGlowWithAlpha(0x40));

        // Drawer Header
        String title = tr.trimToWidth(m.name, dw - 34);
        Gfx.text(c, tr, title, dx + 10, dy + 9, TEXT, false);
        Gfx.text(c, tr, m.category.toUpperCase(), dx + 10, dy + 20, accent, false);
        int cx = dx + dw - 22;
        boolean ch = mx >= cx && mx < cx + 14 && my >= dy + 8 && my < dy + 22;
        Hud.glassPanel(c, cx, dy + 8, 14, 14, ch ? 0x55FB7185 : cardCol(), ch ? 0xFFFB7185 : BORDER);
        Gfx.text(c, tr, "x", cx + 4, dy + 11, ch ? 0xFFFFFFFF : MUTED, false);
        hits.add(new Hit(cx, dy + 8, 14, 14, () -> { configMod = null; drawerScroll = 0; }));
        c.fill(dx + 8, dy + 32, dx + dw - 8, dy + 33, 0x18FFFFFF);

        int viewTop = dy + 38, viewBot = dy + dh - 8, viewH = viewBot - viewTop;
        drawerClipTop = viewTop;
        drawerClipBottom = viewBot;
        drawerScroll = Math.max(0, Math.min(drawerScroll, drawerMaxScroll));

        c.enableScissor(dx + 1, viewTop, dx + dw - 1, viewBot);
        int ix = dx + 8, iw = dw - 16;
        int startY = viewTop - drawerScroll;
        int y = startY;

        if (!(m instanceof ActionModule)) {
            y = drawerToggle(c, tr, ix, y, iw, "Enabled", m.isEnabled(), accent, () -> {
                m.setEnabled(!m.isEnabled());
                Config.save();
            });
        }

        if (m.hasHud) {
            int opPct = Math.round(cfg.widgetOpacity(m.id) * 100);
            y = drawerRow(c, tr, ix, y, iw, "Glass opacity", opPct + "%", mx, my,
                    () -> { cfg.widgetOpacity.put(m.id, Math.max(0.20f, Math.round((cfg.widgetOpacity(m.id) - 0.10f) * 100f) / 100f)); Config.save(); },
                    () -> { cfg.widgetOpacity.put(m.id, Math.min(1.00f, Math.round((cfg.widgetOpacity(m.id) + 0.10f) * 100f) / 100f)); Config.save(); });
            y = drawerToggle(c, tr, ix, y, iw, "Accent bar", cfg.widgetAccent(m.id), accent,
                    () -> { cfg.widgetAccent.put(m.id, !cfg.widgetAccent(m.id)); Config.save(); });
            y = drawerBtn(c, tr, ix, y, iw, "Edit in HUD Layout", mx, my, accent,
                    () -> MinecraftClient.getInstance().setScreen(new HudEditorScreen(this)));
            y = drawerBtn(c, tr, ix, y, iw, "Reset Position", mx, my, accent, () -> {
                cfg.positions.remove(m.id);
                Config.save();
                statusBanner = m.name + " position reset";
                statusBannerUntil = System.currentTimeMillis() + 2000;
            });
        }

        // Per-module specific settings
        y = drawModuleSpecifics(c, tr, m.id, ix, y, iw, mx, my, accent);

        // Description at bottom of drawer
        y += 4;
        for (OrderedText line : tr.wrapLines(Text.literal(m.description), iw)) {
            if (y + 10 > drawerClipTop && y < drawerClipBottom) {
                Gfx.text(c, tr, line, ix, y, DIM, false);
            }
            y += 10;
        }
        c.disableScissor();
        drawerMaxScroll = Math.max(0, (y + 6 - startY) - viewH);
    }

    private int drawModuleSpecifics(DrawContext c, TextRenderer tr, String id, int x, int y, int w, int mx, int my, int accent) {
        Config cfg = Config.get();
        switch (id) {
            case "fps" -> {
                y = drawerToggle(c, tr, x, y, w, "Dynamic colors", cfg.dynamicColors, accent, () -> { cfg.dynamicColors = !cfg.dynamicColors; Config.save(); });
                y = drawerToggle(c, tr, x, y, w, "Drop shadow", cfg.shadow, accent, () -> { cfg.shadow = !cfg.shadow; Config.save(); });
            }
            case "cps" -> {
                y = drawerToggle(c, tr, x, y, w, "Peak & flash", cfg.cpsPeak, accent, () -> { cfg.cpsPeak = !cfg.cpsPeak; Config.save(); });
                y = drawerToggle(c, tr, x, y, w, "Dynamic colors", cfg.dynamicColors, accent, () -> { cfg.dynamicColors = !cfg.dynamicColors; Config.save(); });
            }
            case "keys" -> {
                y = drawerToggle(c, tr, x, y, w, "Smooth press", cfg.smoothKeystrokes, accent, () -> { cfg.smoothKeystrokes = !cfg.smoothKeystrokes; Config.save(); });
                y = drawerRow(c, tr, x, y, w, "HUD scale", String.format("%.1fx", cfg.scale), mx, my,
                        () -> { cfg.scale = Math.max(0.5f, Math.round((cfg.scale - 0.1f) * 10) / 10f); Config.save(); },
                        () -> { cfg.scale = Math.min(2.0f, Math.round((cfg.scale + 0.1f) * 10) / 10f); Config.save(); });
            }
            case "coords" -> y = drawerToggle(c, tr, x, y, w, "Portal sync", cfg.coordsPortal, accent, () -> { cfg.coordsPortal = !cfg.coordsPortal; Config.save(); });
            case "armor" -> y = drawerToggle(c, tr, x, y, w, "Show %", cfg.armorPercent, accent, () -> { cfg.armorPercent = !cfg.armorPercent; Config.save(); });
            case "effects" -> y = drawerToggle(c, tr, x, y, w, "Duration bars", cfg.potionBars, accent, () -> { cfg.potionBars = !cfg.potionBars; Config.save(); });
            case "targethealth" -> y = drawerToggle(c, tr, x, y, w, "Sticky target", cfg.targetSticky, accent, () -> { cfg.targetSticky = !cfg.targetSticky; Config.save(); });
            case "smoothfps" -> {
                y = drawerToggle(c, tr, x, y, w, "Frame budget pacing", cfg.frameBudgetEnabled, accent, () -> { cfg.frameBudgetEnabled = !cfg.frameBudgetEnabled; Config.save(); });
                y = drawerToggle(c, tr, x, y, w, "Smart particle throttle", cfg.smartParticleThrottle, accent, () -> { cfg.smartParticleThrottle = !cfg.smartParticleThrottle; Config.save(); });
                y = drawerToggle(c, tr, x, y, w, "Zero-alloc HUD cache", cfg.hudZeroAllocCache, accent, () -> { cfg.hudZeroAllocCache = !cfg.hudZeroAllocCache; Config.save(); });
                y = drawerRow(c, tr, x, y, w, "Frame budget", cfg.targetFrametimeMs + "ms", mx, my,
                        () -> { cfg.targetFrametimeMs = Math.max(8, cfg.targetFrametimeMs - 1); Config.save(); },
                        () -> { cfg.targetFrametimeMs = Math.min(33, cfg.targetFrametimeMs + 1); Config.save(); });
            }
            case "clock" -> y = drawerToggle(c, tr, x, y, w, "24-hour clock", cfg.clock24h, accent, () -> { cfg.clock24h = !cfg.clock24h; Config.save(); });
            case "waypoint" -> y = drawerToggle(c, tr, x, y, w, "3D world beam", cfg.waypointWorldMarker, accent, () -> { cfg.waypointWorldMarker = !cfg.waypointWorldMarker; Config.save(); });
            case "zoom" -> y = drawerRow(c, tr, x, y, w, "Zoom", cfg.zoomLevel + "x", mx, my,
                    () -> { cfg.zoomLevel = Math.max(2, cfg.zoomLevel - 1); Config.save(); },
                    () -> { cfg.zoomLevel = Math.min(10, cfg.zoomLevel + 1); Config.save(); });
            case "crosshair" -> {
                int ns = Features.CROSS_STYLES.length, nc = Features.CROSS_COLORS.length;
                y = drawerRow(c, tr, x, y, w, "Shape", Features.CROSS_STYLES[cfg.crossStyle], mx, my,
                        () -> { cfg.crossStyle = (cfg.crossStyle + ns - 1) % ns; Config.save(); },
                        () -> { cfg.crossStyle = (cfg.crossStyle + 1) % ns; Config.save(); });
                y = drawerRow(c, tr, x, y, w, "Color", Features.CROSS_COLORS[cfg.crossColor], mx, my,
                        () -> { cfg.crossColor = (cfg.crossColor + nc - 1) % nc; Config.save(); },
                        () -> { cfg.crossColor = (cfg.crossColor + 1) % nc; Config.save(); });
                y = drawerRow(c, tr, x, y, w, "Size", String.valueOf(cfg.crossSize), mx, my,
                        () -> { cfg.crossSize = Math.max(2, cfg.crossSize - 1); Config.save(); },
                        () -> { cfg.crossSize = Math.min(14, cfg.crossSize + 1); Config.save(); });
                y = drawerToggle(c, tr, x, y, w, "Reach markers", cfg.crosshairReach, accent, () -> { cfg.crosshairReach = !cfg.crosshairReach; Config.save(); });
            }
            case "freelook" -> y = drawerToggle(c, tr, x, y, w, "Toggle mode", cfg.freelookToggle, accent, () -> { cfg.freelookToggle = !cfg.freelookToggle; Config.save(); });
            case "perspective" -> y = drawerToggle(c, tr, x, y, w, "Front view", cfg.perspectiveFront, accent, () -> { cfg.perspectiveFront = !cfg.perspectiveFront; Config.save(); });
            case "fullbright" -> y = drawerRow(c, tr, x, y, w, "Strength", cfg.fullbrightLevel + "x", mx, my,
                    () -> { cfg.fullbrightLevel = Math.max(4, cfg.fullbrightLevel - 4); Config.save(); },
                    () -> { cfg.fullbrightLevel = Math.min(16, cfg.fullbrightLevel + 4); Config.save(); });
            case "timechanger" -> {
                int nt = Config.TIME_MODES.length;
                y = drawerRow(c, tr, x, y, w, "Time", Config.TIME_MODES[cfg.timeMode], mx, my,
                        () -> { cfg.timeMode = (cfg.timeMode + nt - 1) % nt; setModule("timechanger", cfg.timeMode > 0); Config.save(); },
                        () -> { cfg.timeMode = (cfg.timeMode + 1) % nt; setModule("timechanger", cfg.timeMode > 0); Config.save(); });
            }
            case "weatherchanger" -> {
                int nw = Config.WEATHER_MODES.length;
                y = drawerRow(c, tr, x, y, w, "Weather", Config.WEATHER_MODES[cfg.weatherMode], mx, my,
                        () -> { cfg.weatherMode = (cfg.weatherMode + nw - 1) % nw; setModule("weatherchanger", cfg.weatherMode > 0); Config.save(); },
                        () -> { cfg.weatherMode = (cfg.weatherMode + 1) % nw; setModule("weatherchanger", cfg.weatherMode > 0); Config.save(); });
            }
            case "lowfire" -> {
                y = drawerRow(c, tr, x, y, w, "Offset", String.format("%.2f", cfg.fireOffset), mx, my,
                        () -> { cfg.fireOffset = Math.max(0.08f, Math.round((cfg.fireOffset - 0.04f) * 100) / 100f); Config.save(); },
                        () -> { cfg.fireOffset = Math.min(0.52f, Math.round((cfg.fireOffset + 0.04f) * 100) / 100f); Config.save(); });
                y = drawerRow(c, tr, x, y, w, "Scale", Math.round(cfg.fireScale * 100) + "%", mx, my,
                        () -> { cfg.fireScale = Math.max(0.55f, Math.round((cfg.fireScale - 0.05f) * 100) / 100f); Config.save(); },
                        () -> { cfg.fireScale = Math.min(1.00f, Math.round((cfg.fireScale + 0.05f) * 100) / 100f); Config.save(); });
                y = drawerToggle(c, tr, x, y, w, "Hide w/ FireRes", cfg.hideFireWithRes, accent, () -> { cfg.hideFireWithRes = !cfg.hideFireWithRes; Config.save(); });
            }
            case "lowshield" -> {
                y = drawerRow(c, tr, x, y, w, "Offset", String.format("%.2f", cfg.shieldOffset), mx, my,
                        () -> { cfg.shieldOffset = Math.max(0.05f, Math.round((cfg.shieldOffset - 0.03f) * 100) / 100f); Config.save(); },
                        () -> { cfg.shieldOffset = Math.min(0.42f, Math.round((cfg.shieldOffset + 0.03f) * 100) / 100f); Config.save(); });
                y = drawerRow(c, tr, x, y, w, "Scale", Math.round(cfg.shieldScale * 100) + "%", mx, my,
                        () -> { cfg.shieldScale = Math.max(0.65f, Math.round((cfg.shieldScale - 0.05f) * 100) / 100f); Config.save(); },
                        () -> { cfg.shieldScale = Math.min(1.00f, Math.round((cfg.shieldScale + 0.05f) * 100) / 100f); Config.save(); });
                y = drawerToggle(c, tr, x, y, w, "Low blocking", cfg.shieldKeepLowBlocking, accent, () -> { cfg.shieldKeepLowBlocking = !cfg.shieldKeepLowBlocking; Config.save(); });
            }
            case "togglesneak" -> y = drawerToggle(c, tr, x, y, w, "Unlock fly sneak", cfg.sneakFlyUnlock, accent, () -> { cfg.sneakFlyUnlock = !cfg.sneakFlyUnlock; Config.save(); });
            case "hurtcam" -> y = drawerRow(c, tr, x, y, w, "Shake", Math.round(cfg.hurtCamIntensity * 100) + "%", mx, my,
                    () -> { cfg.hurtCamIntensity = Math.max(0.0f, Math.round((cfg.hurtCamIntensity - 0.10f) * 100) / 100f); Config.save(); },
                    () -> { cfg.hurtCamIntensity = Math.min(1.0f, Math.round((cfg.hurtCamIntensity + 0.10f) * 100) / 100f); Config.save(); });
            case "scoreboardtweaks" -> {
                y = drawerToggle(c, tr, x, y, w, "Hide numbers", cfg.hideScoreNumbers, accent, () -> { cfg.hideScoreNumbers = !cfg.hideScoreNumbers; Config.save(); });
                y = drawerToggle(c, tr, x, y, w, "Hide sidebar", cfg.hideScoreboard, accent, () -> { cfg.hideScoreboard = !cfg.hideScoreboard; Config.save(); });
                y = drawerRow(c, tr, x, y, w, "Scale", Math.round(cfg.scoreboardScale * 100) + "%", mx, my,
                        () -> { cfg.scoreboardScale = Math.max(0.60f, Math.round((cfg.scoreboardScale - 0.05f) * 100) / 100f); Config.save(); },
                        () -> { cfg.scoreboardScale = Math.min(1.30f, Math.round((cfg.scoreboardScale + 0.05f) * 100) / 100f); Config.save(); });
            }
            case "bossbartweaks" -> {
                y = drawerToggle(c, tr, x, y, w, "Hide bossbar", cfg.hideBossbar, accent, () -> { cfg.hideBossbar = !cfg.hideBossbar; Config.save(); });
                y = drawerRow(c, tr, x, y, w, "Scale", Math.round(cfg.bossbarScale * 100) + "%", mx, my,
                        () -> { cfg.bossbarScale = Math.max(0.55f, Math.round((cfg.bossbarScale - 0.05f) * 100) / 100f); Config.save(); },
                        () -> { cfg.bossbarScale = Math.min(1.15f, Math.round((cfg.bossbarScale + 0.05f) * 100) / 100f); Config.save(); });
            }
            default -> {}
        }
        return y;
    }

    private void drawProfilesTab(DrawContext c, TextRenderer tr, int x, int y, int w, int h, int mx, int my, int accent) {
        Config cfg = Config.get();
        Gfx.text(c, tr, "SAVED PROFILES", x + 2, y + 4, DIM, false);

        // New profile input + Save Current button
        int barY = y + 18;
        int saveW = 94;
        int inW = w - saveW - 6;
        if (profileNameFocused) profileName.update();
        boolean inHov = mx >= x && mx < x + inW && my >= barY && my < barY + 22;
        Hud.glassPanel(c, x, barY, inW, 22, 0xE608080A, profileNameFocused ? accent : (inHov ? 0x38FFFFFF : BORDER));
        String typed = profileName.text.toString();
        String caret = profileNameFocused && (System.currentTimeMillis() / 450) % 2 == 0 ? "_" : "";
        String shown = typed.isEmpty() && !profileNameFocused ? "New profile name..." : tr.trimToWidth(typed + caret, inW - 14);
        Gfx.text(c, tr, shown, x + 8, barY + 7, typed.isEmpty() && !profileNameFocused ? DIM : TEXT, false);
        hits.add(new Hit(x, barY, inW, 22, () -> {
            profileNameFocused = true;
            searchFocused = false;
            renameIndex = -1;
            profileName.sync();
        }));

        int sbX = x + inW + 6;
        boolean sbHov = mx >= sbX && mx < sbX + saveW && my >= barY && my < barY + 22;
        Hud.glassPanel(c, sbX, barY, saveW, 22, sbHov ? cfg.accentWithAlpha(0x36) : cardCol(), sbHov ? accent : BORDER);
        Gfx.text(c, tr, "Save Current", sbX + (saveW - tr.getWidth("Save Current")) / 2, barY + 7, sbHov ? accent : TEXT, false);
        hits.add(new Hit(sbX, barY, saveW, 22, () -> {
            String n = profileName.text.toString().trim();
            if (n.isEmpty()) n = "Profile " + (cfg.profiles.size() + 1);
            cfg.saveProfile(n);
            profileName.text.setLength(0);
            profileNameFocused = false;
            statusBanner = "Saved " + n;
            statusBannerUntil = System.currentTimeMillis() + 2400;
        }));

        int listTop = barY + 28;
        int listBot = y + h - 30;
        int listH = Math.max(40, listBot - listTop);
        profilesScroll = Math.max(0, Math.min(profilesScroll, profilesMaxScroll));

        c.enableScissor(x - 1, listTop, x + w + 1, listBot);
        int startY = listTop - profilesScroll;
        int cy = startY;
        if (cfg.profiles.isEmpty()) {
            Hud.glassPanel(c, x, cy, w, 40, cardCol(), BORDER);
            Gfx.text(c, tr, "No saved profiles yet.", x + 10, cy + 9, TEXT, false);
            Gfx.text(c, tr, "Enter a name above and click Save Current to snapshot your modules & HUD.", x + 10, cy + 22, MUTED, false);
            cy += 48;
        } else {
            int rowW = profilesMaxScroll > 0 ? w - 6 : w;
            for (int i = 0; i < cfg.profiles.size(); i++) {
                Config.UserProfile p = cfg.profiles.get(i);
                boolean active = p.name.equals(cfg.activeProfile);
                boolean visible = cy + 28 > listTop && cy < listBot;
                if (visible) {
                    boolean hov = mx >= x && mx < x + rowW && my >= cy && my < cy + 28;
                    Hud.glassPanel(c, x, cy, rowW, 28, hov ? cardHoverCol() : cardCol(), active ? accent : BORDER);

                    if (renameIndex == i) {
                        renameInput.update();
                        String rt = renameInput.text.toString();
                        String rCaret = (System.currentTimeMillis() / 450) % 2 == 0 ? "_" : "";
                        int rInW = rowW - 126;
                        Hud.glassPanel(c, x + 6, cy + 4, rInW, 20, 0xE608080A, accent);
                        Gfx.text(c, tr, tr.trimToWidth(rt + rCaret, rInW - 10), x + 11, cy + 10, TEXT, false);
                        final int idx = i;
                        int okX = x + rowW - 114;
                        drawProfileRowBtn(c, tr, okX, cy + 4, 52, "Save", mx, my, accent, () -> {
                            if (cfg.renameProfile(idx, renameInput.text.toString())) {
                                statusBanner = "Renamed profile";
                                statusBannerUntil = System.currentTimeMillis() + 2200;
                            }
                            renameIndex = -1;
                        }, listTop, listBot);
                        drawProfileRowBtn(c, tr, okX + 56, cy + 4, 52, "Cancel", mx, my, accent, () -> renameIndex = -1, listTop, listBot);
                    } else {
                        long enabledCount = p.enabled == null ? 0 : p.enabled.values().stream().filter(Boolean::booleanValue).count();
                        String label = tr.trimToWidth(p.name, rowW - 210);
                        Gfx.text(c, tr, label, x + 10, cy + 6, active ? accent : TEXT, false);
                        Gfx.text(c, tr, enabledCount + " modules" + (active ? "  •  ACTIVE" : ""), x + 10, cy + 17, active ? accent : MUTED, false);

                        final int idx = i;
                        int bx = x + rowW - 172;
                        drawProfileRowBtn(c, tr, bx, cy + 4, 50, "Load", mx, my, accent, () -> {
                            cfg.loadProfile(p);
                            statusBanner = "Loaded " + p.name;
                            statusBannerUntil = System.currentTimeMillis() + 2400;
                        }, listTop, listBot);
                        drawProfileRowBtn(c, tr, bx + 54, cy + 4, 56, "Rename", mx, my, accent, () -> {
                            renameIndex = idx;
                            profileNameFocused = false;
                            renameInput.text.setLength(0);
                            renameInput.text.append(p.name);
                            renameInput.sync();
                        }, listTop, listBot);
                        drawProfileRowBtn(c, tr, bx + 114, cy + 4, 52, "Delete", mx, my, 0xFFFB7185, () -> {
                            cfg.deleteProfile(idx);
                            statusBanner = "Deleted profile";
                            statusBannerUntil = System.currentTimeMillis() + 2200;
                        }, listTop, listBot);
                    }
                }
                cy += 33;
            }
        }
        c.disableScissor();

        profilesMaxScroll = Math.max(0, (cy - startY) - listH);
        profilesScroll = Math.min(profilesScroll, profilesMaxScroll);
        if (profilesMaxScroll > 0) {
            int trackX = x + w - 3;
            c.fill(trackX, listTop + 2, trackX + 2, listBot - 2, 0x18FFFFFF);
            int thumbH = Math.max(20, listH * listH / (listH + profilesMaxScroll));
            int thumbY = listTop + 2 + (listH - 4 - thumbH) * profilesScroll / profilesMaxScroll;
            c.fill(trackX, thumbY, trackX + 2, thumbY + thumbH, Config.get().accentWithAlpha(0xCC));
        }

        int btnW = 148;
        int btnY = listBot + 6;
        boolean hov = mx >= x && mx < x + btnW && my >= btnY && my < btnY + 22;
        Hud.glassPanel(c, x, btnY, btnW, 22, hov ? cardHoverCol() : cardCol(), hov ? accent : BORDER);
        String rst = "Reset All HUD Positions";
        Gfx.text(c, tr, rst, x + (btnW - tr.getWidth(rst)) / 2, btnY + 7, TEXT, false);
        hits.add(new Hit(x, btnY, btnW, 22, () -> {
            cfg.positions.clear();
            Config.save();
            statusBanner = "HUD positions reset";
            statusBannerUntil = System.currentTimeMillis() + 2400;
        }));
    }

    private void drawProfileRowBtn(DrawContext c, TextRenderer tr, int x, int y, int w, String label, int mx, int my, int accent, Runnable a, int clipTop, int clipBot) {
        boolean hov = mx >= x && mx < x + w && my >= y && my < y + 20 && my >= clipTop && my < clipBot;
        Hud.glassPanel(c, x, y, w, 20, hov ? cardHoverCol() : 0xCC121216, hov ? accent : BORDER);
        Gfx.text(c, tr, label, x + (w - tr.getWidth(label)) / 2, y + 6, hov ? accent : MUTED, false);
        int top = Math.max(y, clipTop), bot = Math.min(y + 20, clipBot);
        if (bot > top) hits.add(new Hit(x, top, w, bot - top, a));
    }

    private void drawSettings(DrawContext c, TextRenderer tr, int x, int viewTop, int w, int viewH, int mx, int my, int accent) {
        int viewBottom = viewTop + viewH;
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
        y = settingRow(c, tr, x, y, rowW, "Global HUD glass opacity", Math.round(cfg.hudOpacity * 100) + "%", mx, my,
                () -> { cfg.hudOpacity = Math.max(0.20f, Math.round((cfg.hudOpacity - 0.10f) * 100f) / 100f); Config.save(); },
                () -> { cfg.hudOpacity = Math.min(1.00f, Math.round((cfg.hudOpacity + 0.10f) * 100f) / 100f); Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "OLED Glass HUD style", cfg.glassHud, accent, () -> { cfg.glassHud = !cfg.glassHud; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "HUD accent bar", cfg.hudAccentBar, accent, () -> { cfg.hudAccentBar = !cfg.hudAccentBar; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "HUD background", cfg.background, accent, () -> { cfg.background = !cfg.background; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Text drop shadow", cfg.shadow, accent, () -> { cfg.shadow = !cfg.shadow; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Dynamic status colors", cfg.dynamicColors, accent, () -> { cfg.dynamicColors = !cfg.dynamicColors; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "CPS peak & click flash", cfg.cpsPeak, accent, () -> { cfg.cpsPeak = !cfg.cpsPeak; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Smooth keystroke animation", cfg.smoothKeystrokes, accent, () -> { cfg.smoothKeystrokes = !cfg.smoothKeystrokes; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Armor % instead of points", cfg.armorPercent, accent, () -> { cfg.armorPercent = !cfg.armorPercent; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Potion duration bars", cfg.potionBars, accent, () -> { cfg.potionBars = !cfg.potionBars; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Coords Nether/Overworld sync", cfg.coordsPortal, accent, () -> { cfg.coordsPortal = !cfg.coordsPortal; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "3D Waypoint marker in world", cfg.waypointWorldMarker, accent, () -> { cfg.waypointWorldMarker = !cfg.waypointWorldMarker; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "24-hour clock format", cfg.clock24h, accent, () -> { cfg.clock24h = !cfg.clock24h; Config.save(); });

        y = settingSection(c, tr, x, y + 2, "EDITOR & CROSSHAIR");
        y = settingToggle(c, tr, x, y, rowW, "HUD editor snap grid (4px)", cfg.snapToGrid, accent, () -> { cfg.snapToGrid = !cfg.snapToGrid; Config.save(); });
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
        y = settingToggle(c, tr, x, y, rowW, "Crosshair reach & hit markers", cfg.crosshairReach, accent, () -> { cfg.crosshairReach = !cfg.crosshairReach; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Free Look toggle mode", cfg.freelookToggle, accent, () -> { cfg.freelookToggle = !cfg.freelookToggle; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Quick Perspective front view", cfg.perspectiveFront, accent, () -> { cfg.perspectiveFront = !cfg.perspectiveFront; Config.save(); });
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
        y = settingToggle(c, tr, x, y, rowW, "Hide fire with Fire Resistance", cfg.hideFireWithRes, accent, () -> { cfg.hideFireWithRes = !cfg.hideFireWithRes; Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Low shield offset", String.format("%.2f", cfg.shieldOffset), mx, my,
                () -> { cfg.shieldOffset = Math.max(0.05f, Math.round((cfg.shieldOffset - 0.03f) * 100) / 100f); Config.save(); },
                () -> { cfg.shieldOffset = Math.min(0.42f, Math.round((cfg.shieldOffset + 0.03f) * 100) / 100f); Config.save(); });
        y = settingRow(c, tr, x, y, rowW, "Low shield scale", Math.round(cfg.shieldScale * 100) + "%", mx, my,
                () -> { cfg.shieldScale = Math.max(0.65f, Math.round((cfg.shieldScale - 0.05f) * 100) / 100f); Config.save(); },
                () -> { cfg.shieldScale = Math.min(1.00f, Math.round((cfg.shieldScale + 0.05f) * 100) / 100f); Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Keep shield low while blocking", cfg.shieldKeepLowBlocking, accent, () -> { cfg.shieldKeepLowBlocking = !cfg.shieldKeepLowBlocking; Config.save(); });
        y = settingToggle(c, tr, x, y, rowW, "Unlock Toggle Sneak when flying", cfg.sneakFlyUnlock, accent, () -> { cfg.sneakFlyUnlock = !cfg.sneakFlyUnlock; Config.save(); });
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

        Gfx.text(c, tr, "Tip: Click the 3-bar icon on any module card for inline settings.", x + 2, y + 2, DIM, false);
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

    private int drawerToggle(DrawContext c, TextRenderer tr, int x, int y, int w, String label, boolean on, int accent, Runnable a) {
        if (y + 22 > drawerClipTop && y < drawerClipBottom) {
            Hud.glassPanel(c, x, y, w, 22, cardCol(), on ? Config.get().accentWithAlpha(0x45) : BORDER);
            Gfx.text(c, tr, tr.trimToWidth(label, w - 36), x + 8, y + 7, TEXT, false);
            int tw = 20, th = 10, tx = x + w - tw - 7, ty = y + 6;
            Hud.round(c, tx, ty, tw, th, on ? accent : 0xFF26262A);
            int kx = on ? tx + tw - th + 1 : tx + 1;
            Hud.round(c, kx, ty + 1, th - 2, th - 2, on ? Config.get().onAccentColor() : 0xFFF2F2F2);
            int top = Math.max(y, drawerClipTop), bot = Math.min(y + 22, drawerClipBottom);
            if (bot > top) hits.add(new Hit(x, top, w, bot - top, a));
        }
        return y + 25;
    }

    private int drawerRow(DrawContext c, TextRenderer tr, int x, int y, int w, String label, String val, int mx, int my, Runnable minus, Runnable plus) {
        if (y + 22 > drawerClipTop && y < drawerClipBottom) {
            Hud.glassPanel(c, x, y, w, 22, cardCol(), BORDER);
            Gfx.text(c, tr, tr.trimToWidth(label, w - 76), x + 8, y + 7, TEXT, false);
            int bx = x + w - 70;
            drawerSmallBtn(c, tr, bx, y + 3, "-", mx, my, minus);
            Gfx.text(c, tr, val, bx + 16 + (34 - tr.getWidth(val)) / 2, y + 7, TEXT, false);
            drawerSmallBtn(c, tr, bx + 50, y + 3, "+", mx, my, plus);
        }
        return y + 25;
    }

    private void drawerSmallBtn(DrawContext c, TextRenderer tr, int x, int y, String s, int mx, int my, Runnable a) {
        boolean hov = mx >= x && mx < x + 16 && my >= y && my < y + 16 && my >= drawerClipTop && my < drawerClipBottom;
        Hud.glassPanel(c, x, y, 16, 16, hov ? cardHoverCol() : 0xCC161618, hov ? Config.get().accentColor() : BORDER);
        Gfx.text(c, tr, s, x + (16 - tr.getWidth(s)) / 2, y + 4, TEXT, false);
        int top = Math.max(y, drawerClipTop), bot = Math.min(y + 16, drawerClipBottom);
        if (bot > top) hits.add(new Hit(x, top, 16, bot - top, a));
    }

    private int drawerBtn(DrawContext c, TextRenderer tr, int x, int y, int w, String label, int mx, int my, int accent, Runnable a) {
        if (y + 20 > drawerClipTop && y < drawerClipBottom) {
            boolean hov = mx >= x && mx < x + w && my >= y && my < y + 20 && my >= drawerClipTop && my < drawerClipBottom;
            Hud.glassPanel(c, x, y, w, 20, hov ? cardHoverCol() : cardCol(), hov ? accent : BORDER);
            Gfx.text(c, tr, label, x + (w - tr.getWidth(label)) / 2, y + 6, hov ? TEXT : MUTED, false);
            int top = Math.max(y, drawerClipTop), bot = Math.min(y + 20, drawerClipBottom);
            if (bot > top) hits.add(new Hit(x, top, w, bot - top, a));
        }
        return y + 23;
    }

    private int settingSection(DrawContext c, TextRenderer tr, int x, int y, String title) {
        if (y + 14 > settingsClipTop && y < settingsClipBottom) {
            Gfx.text(c, tr, title, x + 2, y + 4, DIM, false);
        }
        return y + 16;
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
        c.fill(x + 7, y + 3, x + 11, y + 5, 0xFFE0F7FF);
        c.fill(x + 3, y + 6, x + 6, y + 12, accent);
        c.fill(x + 4, y + 12, x + 7, y + 15, accent);
        c.fill(x + 12, y + 6, x + 15, y + 12, 0xFF3B82F6);
        c.fill(x + 11, y + 12, x + 14, y + 15, 0xFF6366F1);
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
            if (configMod != null) {
                float s = scale();
                int smx = Math.round((float) mx / s);
                if (smx >= px + pw - 10 - DRAWER_W) {
                    drawerScroll = Math.max(0, Math.min(drawerMaxScroll, drawerScroll + step * 22));
                    return true;
                }
            }
            scrollRows += step;
            return true;
        }
        if (tab == Tab.SETTINGS) {
            settingsScroll = Math.max(0, Math.min(settingsMaxScroll, settingsScroll + step * 24));
            return true;
        }
        if (tab == Tab.PROFILES) {
            profilesScroll = Math.max(0, Math.min(profilesMaxScroll, profilesScroll + step * 24));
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
