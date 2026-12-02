package dev.solocraft.client;

import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.text.Text;
import org.lwjgl.glfw.GLFW;

/** Drag HUD elements where you want them. Mouse and keys are read through Input (works on every 1.21.x). */
public class HudEditorScreen extends Screen {
    private Module dragging;
    private int offX, offY;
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
        Input.sticky(true);
        Config cfg = Config.get();
        int accent = cfg.accentColor();

        if (shift.rising(Input.keyDown(GLFW.GLFW_KEY_RIGHT_SHIFT))) {
            close();
            return;
        }
        if (reset.rising(Input.keyDown(GLFW.GLFW_KEY_R))) {
            cfg.positions.clear();
            Config.save();
        }
        if (gridKey.rising(Input.keyDown(GLFW.GLFW_KEY_G))) {
            cfg.snapToGrid = !cfg.snapToGrid;
            Config.save();
        }

        int barW = 318, barH = 26;
        int barX = (width - barW) / 2, barY = height - 38;
        int snapBtnX = barX + 122, snapBtnW = 72;
        int resetBtnX = barX + 198, resetBtnW = 54;
        int doneBtnX = barX + 256, doneBtnW = 54;

        boolean down = Input.mouseDown(0);
        snapCenterX = false;
        snapCenterY = false;

        if (mouse.rising(down)) {
            if (mx >= snapBtnX && mx <= snapBtnX + snapBtnW && my >= barY + 4 && my <= barY + barH - 4) {
                cfg.snapToGrid = !cfg.snapToGrid;
                Config.save();
            } else if (mx >= resetBtnX && mx <= resetBtnX + resetBtnW && my >= barY + 4 && my <= barY + barH - 4) {
                cfg.positions.clear();
                Config.save();
            } else if (mx >= doneBtnX && mx <= doneBtnX + doneBtnW && my >= barY + 4 && my <= barY + barH - 4) {
                close();
                return;
            } else {
                for (int i = Modules.ALL.size() - 1; i >= 0; i--) {
                    Module m = Modules.ALL.get(i);
                    if (!m.hasHud || !m.isEnabled() || m.lastW == 0) continue;
                    if (mx >= m.lastX && mx <= m.lastX + m.lastW && my >= m.lastY && my <= m.lastY + m.lastH) {
                        dragging = m;
                        offX = mx - m.lastX;
                        offY = my - m.lastY;
                        break;
                    }
                }
            }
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
        if (dragging != null && !down) {
            dragging = null;
            Config.save();
        }

        // Clear transparent backdrop so you position HUD elements directly over your world
        c.fillGradient(0, 0, width, height, 0x1005070B, 0x1C090C12);

        // Subtle alignment grid + center axes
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
            boolean isHov = dragging == null && mx >= m.lastX && mx <= m.lastX + m.lastW && my >= m.lastY && my <= m.lastY + m.lastH;
            if (isHov) hovered = m;
            boolean active = m == dragging || isHov;
            int col = m == dragging ? accent : (isHov ? 0xCCFFFFFF : 0x3CFFFFFF);
            if (active) c.fill(m.lastX, m.lastY, m.lastX + m.lastW, m.lastY + m.lastH, m == dragging ? cfg.accentWithAlpha(0x22) : 0x14FFFFFF);
            Gfx.border(c, m.lastX - 1, m.lastY - 1, m.lastW + 2, m.lastH + 2, col);
        }

        Module focus = dragging != null ? dragging : hovered;
        if (focus != null) {
            String tag = focus.name + "  (" + focus.lastX + ", " + focus.lastY + ")";
            int tw = Hud.tr().getWidth(tag) + 10;
            int bx = Math.max(4, Math.min(width - tw - 4, focus.lastX));
            int by = focus.lastY > 20 ? focus.lastY - 15 : focus.lastY + focus.lastH + 4;
            Hud.glassPanel(c, bx, by, tw, 13, 0xE6090C12, cfg.accentWithAlpha(0x99));
            Gfx.text(c, Hud.tr(), tag, bx + 5, by + 3, 0xFFF1F5F9, false);
        }

        // Bottom Obsidian Studio control pill
        Hud.glassPanel(c, barX, barY, barW, barH, 0xEB090C12, 0x2EFFFFFF);
        Gfx.text(c, Hud.tr(), "HUD", barX + 10, barY + 9, accent, false);
        Gfx.text(c, Hud.tr(), "Drag widgets", barX + 34, barY + 9, 0xFFCBD5E1, false);

        boolean hSnap = mx >= snapBtnX && mx <= snapBtnX + snapBtnW && my >= barY + 4 && my <= barY + barH - 4;
        Hud.glassPanel(c, snapBtnX, barY + 4, snapBtnW, barH - 8, cfg.snapToGrid ? cfg.accentWithAlpha(0x30) : (hSnap ? 0xFF1F2737 : 0xFF141925), cfg.snapToGrid ? accent : 0x26FFFFFF);
        String snapLbl = cfg.snapToGrid ? "Snap: ON" : "Snap: OFF";
        Gfx.text(c, Hud.tr(), snapLbl, snapBtnX + (snapBtnW - Hud.tr().getWidth(snapLbl)) / 2, barY + 9, cfg.snapToGrid ? accent : 0xFF94A3B8, false);

        boolean hReset = mx >= resetBtnX && mx <= resetBtnX + resetBtnW && my >= barY + 4 && my <= barY + barH - 4;
        Hud.glassPanel(c, resetBtnX, barY + 4, resetBtnW, barH - 8, hReset ? 0xFF1F2737 : 0xFF141925, 0x26FFFFFF);
        Gfx.text(c, Hud.tr(), "Reset", resetBtnX + (resetBtnW - Hud.tr().getWidth("Reset")) / 2, barY + 9, 0xFFE2E8F0, false);

        boolean hDone = mx >= doneBtnX && mx <= doneBtnX + doneBtnW && my >= barY + 4 && my <= barY + barH - 4;
        Hud.glassPanel(c, doneBtnX, barY + 4, doneBtnW, barH - 8, hDone ? accent : cfg.accentWithAlpha(0x36), accent);
        Gfx.text(c, Hud.tr(), "Done", doneBtnX + (doneBtnW - Hud.tr().getWidth("Done")) / 2, barY + 9, hDone ? 0xFF090C12 : 0xFFF8FAFC, false);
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
