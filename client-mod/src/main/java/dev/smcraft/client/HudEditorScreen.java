package dev.smcraft.client;

import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.text.Text;
import org.lwjgl.glfw.GLFW;

/**
 * Live-preview HUD layout editor: snap grid, center axes, live scale handle,
 * per-widget glass opacity & accent toggle, and SM Craft bottom-center CTA bar.
 */
public class HudEditorScreen extends Screen {
    private Module dragging;
    private Module scaling;
    private Module selected;
    private int offX, offY;
    private int scaleStartX;
    private float scaleStartVal;
    private boolean snapCenterX, snapCenterY;
    private final Screen parent;
    private final Input.Edge mouse;
    private final Input.Edge shift;
    private final Input.Edge reset;
    private final Input.Edge gridKey;
    private boolean failed;

    public HudEditorScreen(Screen parent) {
        super(Text.literal("Edit HUD Layout"));
        this.parent = parent;
        Input.beginScreen();
        mouse = new Input.Edge(Input.mouseDown(0));
        shift = new Input.Edge(Input.keyDown(GLFW.GLFW_KEY_RIGHT_SHIFT));
        reset = new Input.Edge(Input.keyDown(GLFW.GLFW_KEY_R));
        gridKey = new Input.Edge(Input.keyDown(GLFW.GLFW_KEY_G));
    }

    @Override
    public boolean shouldPause() {
        return false;
    }

    public void renderBackground(DrawContext context) {}

    public void renderBackground(DrawContext context, int mouseX, int mouseY, float delta) {}

    @Override
    public void render(DrawContext c, int mouseX, int mouseY, float delta) {
        try {
            draw(c, mouseX, mouseY);
        } catch (Throwable t) {
            SoloClient.LOG.error("HUD editor error", t);
            Chat.error("menu error, closing it: " + Chat.brief(t));
            if (!failed) {
                failed = true;
                MinecraftClient.getInstance().execute(this::close);
            }
        }
    }

    private void draw(DrawContext c, int mx, int my) {
        Config cfg = Config.get();
        TextRenderer tr = Hud.tr();
        int accent = cfg.accentColor();

        if (shift.rising(Input.keyDown(GLFW.GLFW_KEY_RIGHT_SHIFT))) {
            close();
            return;
        }
        if (reset.rising(Input.keyDown(GLFW.GLFW_KEY_R))) {
            resetAll(cfg);
        }
        if (gridKey.rising(Input.keyDown(GLFW.GLFW_KEY_G))) {
            cfg.snapToGrid = !cfg.snapToGrid;
            Config.save();
        }

        // Bottom-center SM Craft floating CTA bar
        int barW = 356, barH = 26;
        int barX = (width - barW) / 2, barY = height - 38;
        int snapBtnX = barX + 124, snapBtnW = 72;
        int resetBtnX = barX + 200, resetBtnW = 86;
        int doneBtnX = barX + 290, doneBtnW = 58;

        // Per-widget inspector bar above CTA when a widget is selected
        int inspW = 286, inspH = 22;
        int inspX = (width - inspW) / 2, inspY = barY - 28;
        boolean hasSel = selected != null && selected.hasHud && selected.isEnabled();
        int opMinusX = inspX + 114, opPlusX = inspX + 162;
        int accBtnX = inspX + 188, accBtnW = 68;
        int clrBtnX = inspX + 260, clrBtnW = 20;

        boolean down = Input.mouseDown(0);
        snapCenterX = false;
        snapCenterY = false;

        if (mouse.rising(down)) {
            if (mx >= snapBtnX && mx <= snapBtnX + snapBtnW && my >= barY + 4 && my <= barY + barH - 4) {
                cfg.snapToGrid = !cfg.snapToGrid;
                Config.save();
            } else if (mx >= resetBtnX && mx <= resetBtnX + resetBtnW && my >= barY + 4 && my <= barY + barH - 4) {
                resetAll(cfg);
            } else if (mx >= doneBtnX && mx <= doneBtnX + doneBtnW && my >= barY + 4 && my <= barY + barH - 4) {
                close();
                return;
            } else if (hasSel && my >= inspY + 3 && my <= inspY + inspH - 3 && mx >= inspX && mx <= inspX + inspW) {
                String id = selected.id;
                if (mx >= opMinusX && mx <= opMinusX + 16) {
                    float next = Math.max(0.20f, Math.round((cfg.widgetOpacity(id) - 0.10f) * 100f) / 100f);
                    cfg.widgetOpacity.put(id, next);
                    Config.save();
                } else if (mx >= opPlusX && mx <= opPlusX + 16) {
                    float next = Math.min(1.00f, Math.round((cfg.widgetOpacity(id) + 0.10f) * 100f) / 100f);
                    cfg.widgetOpacity.put(id, next);
                    Config.save();
                } else if (mx >= accBtnX && mx <= accBtnX + accBtnW) {
                    cfg.widgetAccent.put(id, !cfg.widgetAccent(id));
                    Config.save();
                } else if (mx >= clrBtnX && mx <= clrBtnX + clrBtnW) {
                    cfg.positions.remove(id);
                    cfg.widgetOpacity.remove(id);
                    cfg.widgetAccent.remove(id);
                    Config.save();
                }
            } else {
                // Check live scale handle on selected/visible widgets first
                boolean hitHandle = false;
                if (selected != null && selected.hasHud && selected.isEnabled() && selected.lastW > 0) {
                    int hx = selected.lastX + selected.lastW - 3;
                    int hy = selected.lastY + selected.lastH - 3;
                    if (mx >= hx - 4 && mx <= hx + 8 && my >= hy - 4 && my <= hy + 8) {
                        scaling = selected;
                        scaleStartX = mx;
                        scaleStartVal = cfg.scale;
                        hitHandle = true;
                    }
                }
                if (!hitHandle) {
                    selected = null;
                    for (int i = Modules.ALL.size() - 1; i >= 0; i--) {
                        Module m = Modules.ALL.get(i);
                        if (!m.hasHud || !m.isEnabled() || m.lastW == 0) continue;
                        if (mx >= m.lastX && mx <= m.lastX + m.lastW && my >= m.lastY && my <= m.lastY + m.lastH) {
                            dragging = m;
                            selected = m;
                            offX = mx - m.lastX;
                            offY = my - m.lastY;
                            break;
                        }
                    }
                }
            }
        } else if (scaling != null && down) {
            float deltaS = (mx - scaleStartX) / 120.0f;
            float next = Math.max(0.5f, Math.min(2.0f, Math.round((scaleStartVal + deltaS) * 20f) / 20f));
            cfg.scale = next;
        } else if (dragging != null && down) {
            int nx = mx - offX;
            int ny = my - offY;
            if (cfg.snapToGrid) {
                nx = Math.round(nx / 4f) * 4;
                ny = Math.round(ny / 4f) * 4;
            }
            int cx = nx + dragging.lastW / 2;
            int cy = ny + dragging.lastH / 2;
            if (Math.abs(cx - width / 2) <= 5) {
                nx = width / 2 - dragging.lastW / 2;
                snapCenterX = true;
            }
            if (Math.abs(cy - height / 2) <= 5) {
                ny = height / 2 - dragging.lastH / 2;
                snapCenterY = true;
            }
            nx = Math.max(2, Math.min(width - Math.max(12, dragging.lastW) - 2, nx));
            ny = Math.max(2, Math.min(height - Math.max(12, dragging.lastH) - 2, ny));
            dragging.moveTo(nx, ny);
            dragging.lastX = dragging.x();
            dragging.lastY = dragging.y();
        }
        if ((dragging != null || scaling != null) && !down) {
            dragging = null;
            scaling = null;
            Config.save();
        }

        // Transparent OLED backdrop over live world
        c.fillGradient(0, 0, width, height, 0x16000000, 0x26000000);

        // Alignment grid + center axes
        if (cfg.snapToGrid) {
            for (int gx = 16; gx < width; gx += 16) c.fill(gx, 0, gx + 1, height, 0x0AFFFFFF);
            for (int gy = 16; gy < height; gy += 16) c.fill(0, gy, width, gy + 1, 0x0AFFFFFF);
        }
        c.fill(width / 2, 0, width / 2 + 1, height, snapCenterX ? cfg.accentWithAlpha(0xB8) : 0x1EFFFFFF);
        c.fill(0, height / 2, width, height / 2 + 1, snapCenterY ? cfg.accentWithAlpha(0xB8) : 0x1EFFFFFF);

        Hud.drawAll(c, true);

        Module hovered = null;
        for (Module m : Modules.ALL) {
            if (!m.hasHud || !m.isEnabled() || m.lastW == 0 || Hud.isBroken(m)) continue;
            boolean isHov = dragging == null && scaling == null && mx >= m.lastX && mx <= m.lastX + m.lastW && my >= m.lastY && my <= m.lastY + m.lastH;
            if (isHov) hovered = m;
            boolean active = m == dragging || m == selected || isHov;
            int col = (m == dragging || m == selected) ? accent : (isHov ? 0xCCFFFFFF : 0x3CFFFFFF);
            if (active) c.fill(m.lastX, m.lastY, m.lastX + m.lastW, m.lastY + m.lastH, (m == dragging || m == selected) ? cfg.accentWithAlpha(0x22) : 0x14FFFFFF);
            Gfx.border(c, m.lastX - 1, m.lastY - 1, m.lastW + 2, m.lastH + 2, col);
            if (m == selected) {
                // Live scale handle on bottom-right corner
                int hx = m.lastX + m.lastW - 3;
                int hy = m.lastY + m.lastH - 3;
                c.fill(hx, hy, hx + 6, hy + 6, accent);
                Gfx.border(c, hx - 1, hy - 1, 8, 8, 0xFF09090B);
            }
        }

        Module focus = dragging != null ? dragging : (scaling != null ? scaling : (hovered != null ? hovered : selected));
        if (focus != null) {
            String tag = scaling != null
                    ? focus.name + "  " + String.format("%.2fx", cfg.scale)
                    : focus.name + "  (" + focus.lastX + ", " + focus.lastY + ")";
            int tw = tr.getWidth(tag) + 10;
            int bx = Math.max(4, Math.min(width - tw - 4, focus.lastX));
            int by = focus.lastY > 20 ? focus.lastY - 15 : focus.lastY + focus.lastH + 4;
            Hud.glassPanel(c, bx, by, tw, 13, Config.MENU_BG, cfg.accentWithAlpha(0x99));
            Gfx.text(c, tr, tag, bx + 5, by + 3, 0xFFF2F2F2, false);
        }

        // Per-widget glass opacity & accent bar inspector
        hasSel = selected != null && selected.hasHud && selected.isEnabled();
        if (hasSel) {
            String id = selected.id;
            Hud.glassPanel(c, inspX, inspY, inspW, inspH, Config.MENU_BG, cfg.glassGlowWithAlpha(0x36));
            String wName = tr.trimToWidth(selected.name, 78);
            Gfx.text(c, tr, wName, inspX + 8, inspY + 7, 0xFFF2F2F2, false);
            Gfx.text(c, tr, "Glass", inspX + 86, inspY + 7, 0xFFA3A3A8, false);
            drawMiniBtn(c, tr, opMinusX, inspY + 3, 16, 16, "-", mx, my, accent, false);
            String opTxt = Math.round(cfg.widgetOpacity(id) * 100) + "%";
            Gfx.text(c, tr, opTxt, opMinusX + 16 + (30 - tr.getWidth(opTxt)) / 2, inspY + 7, 0xFFF2F2F2, false);
            drawMiniBtn(c, tr, opPlusX, inspY + 3, 16, 16, "+", mx, my, accent, false);
            boolean accOn = cfg.widgetAccent(id);
            drawMiniBtn(c, tr, accBtnX, inspY + 3, accBtnW, 16, accOn ? "Accent: ON" : "Accent: OFF", mx, my, accent, accOn);
            drawMiniBtn(c, tr, clrBtnX, inspY + 3, clrBtnW, 16, "R", mx, my, accent, false);
        }

        // Bottom SM Craft OLED Glass control pill
        Hud.glassPanel(c, barX, barY, barW, barH, Config.MENU_BG, cfg.glassGlowWithAlpha(0x36));
        Gfx.drawLogo(c, barX + 7, barY + 6, 14);
        Gfx.text(c, tr, "SM CRAFT HUD", barX + 26, barY + 9, accent, false);

        boolean hSnap = mx >= snapBtnX && mx <= snapBtnX + snapBtnW && my >= barY + 4 && my <= barY + barH - 4;
        Hud.glassPanel(c, snapBtnX, barY + 4, snapBtnW, barH - 8, cfg.snapToGrid ? cfg.accentWithAlpha(0x30) : (hSnap ? 0xFF202024 : 0xFF121214), cfg.snapToGrid ? accent : 0x24FFFFFF);
        String snapLbl = cfg.snapToGrid ? "Snap: ON" : "Snap: OFF";
        Gfx.text(c, tr, snapLbl, snapBtnX + (snapBtnW - tr.getWidth(snapLbl)) / 2, barY + 9, cfg.snapToGrid ? accent : 0xFFA3A3A8, false);

        boolean hReset = mx >= resetBtnX && mx <= resetBtnX + resetBtnW && my >= barY + 4 && my <= barY + barH - 4;
        Hud.glassPanel(c, resetBtnX, barY + 4, resetBtnW, barH - 8, hReset ? 0xFF202024 : 0xFF121214, 0x24FFFFFF);
        Gfx.text(c, tr, "Reset Layout", resetBtnX + (resetBtnW - tr.getWidth("Reset Layout")) / 2, barY + 9, 0xFFE5E5E7, false);

        boolean hDone = mx >= doneBtnX && mx <= doneBtnX + doneBtnW && my >= barY + 4 && my <= barY + barH - 4;
        Hud.glassPanel(c, doneBtnX, barY + 4, doneBtnW, barH - 8, hDone ? accent : cfg.accentWithAlpha(0x36), accent);
        Gfx.text(c, tr, "Done", doneBtnX + (doneBtnW - tr.getWidth("Done")) / 2, barY + 9, hDone ? cfg.onAccentColor() : 0xFFF2F2F2, false);
    }

    private static void drawMiniBtn(DrawContext c, TextRenderer tr, int x, int y, int w, int h, String label, int mx, int my, int accent, boolean active) {
        boolean hov = mx >= x && mx < x + w && my >= y && my < y + h;
        Hud.glassPanel(c, x, y, w, h, active ? Config.get().accentWithAlpha(0x30) : (hov ? 0xFF202024 : 0xFF121214), active ? accent : (hov ? 0x44FFFFFF : 0x24FFFFFF));
        Gfx.text(c, tr, label, x + (w - tr.getWidth(label)) / 2, y + 4, active ? accent : 0xFFE5E5E7, false);
    }

    private void resetAll(Config cfg) {
        dragging = null;
        scaling = null;
        cfg.positions.clear();
        cfg.widgetOpacity.clear();
        cfg.widgetAccent.clear();
        cfg.scale = 1.25f;
        Config.save();
    }

    public boolean mouseScrolled(double mx, double my, double vertical) {
        if (vertical == 0.0) return false;
        Config cfg = Config.get();
        float step = vertical > 0 ? 0.05f : -0.05f;
        cfg.scale = Math.max(0.5f, Math.min(2.0f, Math.round((cfg.scale + step) * 20f) / 20f));
        Config.save();
        return true;
    }

    public boolean mouseScrolled(double mx, double my, double horizontal, double vertical) {
        return mouseScrolled(mx, my, vertical);
    }

    @Override
    public void removed() {
        Input.sticky(false);
        Config.save();
    }

    @Override
    public void close() {
        Config.save();
        MinecraftClient mc = MinecraftClient.getInstance();
        mc.setScreen(parent);
    }
}
