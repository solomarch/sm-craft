package dev.solocraft.client;

import net.minecraft.client.MinecraftClient;
import org.lwjgl.glfw.GLFW;

/**
 * Reads the mouse and keyboard straight from the window. The menu screens use this instead of
 * overriding Screen.mouseClicked / keyPressed, whose parameters changed in Minecraft 1.21.9,
 * so the same screens work on every version.
 */
public final class Input {
    private Input() {}

    private static long stickyWindow;
    private static boolean stickyState;

    private static long handle() {
        MinecraftClient mc = MinecraftClient.getInstance();
        return mc.getWindow() == null ? 0L : mc.getWindow().getHandle();
    }

    /** Returns true if {@code key} is a valid GLFW keyboard token (avoids GLFW_INVALID_ENUM spam). */
    public static boolean isValidKey(int key) {
        return key == GLFW.GLFW_KEY_SPACE
                || key == GLFW.GLFW_KEY_APOSTROPHE
                || (key >= GLFW.GLFW_KEY_COMMA && key <= GLFW.GLFW_KEY_9)
                || key == GLFW.GLFW_KEY_SEMICOLON
                || key == GLFW.GLFW_KEY_EQUAL
                || (key >= GLFW.GLFW_KEY_A && key <= GLFW.GLFW_KEY_RIGHT_BRACKET)
                || key == GLFW.GLFW_KEY_GRAVE_ACCENT
                || key == GLFW.GLFW_KEY_WORLD_1
                || key == GLFW.GLFW_KEY_WORLD_2
                || (key >= GLFW.GLFW_KEY_ESCAPE && key <= GLFW.GLFW_KEY_END)
                || (key >= GLFW.GLFW_KEY_CAPS_LOCK && key <= GLFW.GLFW_KEY_PAUSE)
                || (key >= GLFW.GLFW_KEY_F1 && key <= GLFW.GLFW_KEY_F25)
                || (key >= GLFW.GLFW_KEY_KP_0 && key <= GLFW.GLFW_KEY_KP_EQUAL)
                || (key >= GLFW.GLFW_KEY_LEFT_SHIFT && key <= GLFW.GLFW_KEY_MENU);
    }

    public static boolean mouseDown(int button) {
        long h = handle();
        return h != 0 && GLFW.glfwGetMouseButton(h, button) == GLFW.GLFW_PRESS;
    }

    public static boolean keyDown(int key) {
        long h = handle();
        return h != 0 && isValidKey(key) && GLFW.glfwGetKey(h, key) == GLFW.GLFW_PRESS;
    }

    /** With sticky buttons on, a very fast click is still seen by the next poll. */
    public static void sticky(boolean on) {
        long h = handle();
        if (h == 0) return;
        if (h == stickyWindow && on == stickyState) return;
        stickyWindow = h;
        stickyState = on;
        GLFW.glfwSetInputMode(h, GLFW.GLFW_STICKY_MOUSE_BUTTONS, on ? GLFW.GLFW_TRUE : GLFW.GLFW_FALSE);
    }

    /** Turns sticky on and clears any click left over from before the screen opened. */
    public static void beginScreen() {
        sticky(true);
        mouseDown(0);
        mouseDown(1);
    }

    /** Detects a button or key going down / up between frames. */
    public static final class Edge {
        private boolean prev;

        public Edge(boolean initial) { prev = initial; }

        public boolean rising(boolean now) {
            boolean r = now && !prev;
            prev = now;
            return r;
        }

        public boolean falling(boolean now) {
            boolean r = !now && prev;
            prev = now;
            return r;
        }

        public boolean held() { return prev; }
    }

    /** Types into a text by polling keys (letters, digits, space, minus, backspace). */
    public static final class Typing {
        private static final long BACKSPACE_INITIAL_DELAY_NS = 450_000_000L;
        private static final long BACKSPACE_REPEAT_NS = 50_000_000L;
        private final boolean[] prev = new boolean[GLFW.GLFW_KEY_LAST + 1];
        private long backHeldNs;
        private long lastBackspaceNs;
        public final StringBuilder text = new StringBuilder();

        /** Call when the box gets focus so keys that are already down are not typed. */
        public void sync() {
            for (int k = GLFW.GLFW_KEY_SPACE; k <= GLFW.GLFW_KEY_LAST; k++) {
                prev[k] = isValidKey(k) && keyDown(k);
            }
        }

        /** Returns true when the text changed. */
        public boolean update() {
            boolean changed = false;
            for (int k = GLFW.GLFW_KEY_SPACE; k <= GLFW.GLFW_KEY_Z; k++) {
                if (!isValidKey(k)) continue;
                boolean d = keyDown(k);
                if (d && !prev[k] && text.length() < 40) {
                    if (k >= GLFW.GLFW_KEY_A && k <= GLFW.GLFW_KEY_Z) { text.append((char) ('a' + (k - GLFW.GLFW_KEY_A))); changed = true; }
                    else if (k >= GLFW.GLFW_KEY_0 && k <= GLFW.GLFW_KEY_9) { text.append((char) ('0' + (k - GLFW.GLFW_KEY_0))); changed = true; }
                    else if (k == GLFW.GLFW_KEY_SPACE) { text.append(' '); changed = true; }
                    else if (k == GLFW.GLFW_KEY_MINUS) { text.append('-'); changed = true; }
                }
                prev[k] = d;
            }
            boolean b = keyDown(GLFW.GLFW_KEY_BACKSPACE);
            long now = System.nanoTime();
            if (b) {
                if (backHeldNs == 0L) {
                    backHeldNs = now;
                    lastBackspaceNs = now;
                    changed |= backspace();
                } else if (now - backHeldNs >= BACKSPACE_INITIAL_DELAY_NS
                        && now - lastBackspaceNs >= BACKSPACE_REPEAT_NS) {
                    lastBackspaceNs = now;
                    changed |= backspace();
                }
            } else {
                backHeldNs = 0L;
                lastBackspaceNs = 0L;
            }
            return changed;
        }

        private boolean backspace() {
            if (text.length() == 0) return false;
            text.setLength(text.length() - 1);
            return true;
        }
    }
}
