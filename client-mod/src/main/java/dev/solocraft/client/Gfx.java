package dev.solocraft.client;

import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.client.util.InputUtil;
import net.minecraft.client.util.math.MatrixStack;
import net.minecraft.text.OrderedText;
import net.minecraft.util.Identifier;

import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;

/**
 * The few Minecraft calls whose shape changed between 1.21 and 1.21.11, resolved once
 * into zero-allocation MethodHandles by parameter/return TYPES so one jar works cleanly
 * across 1.21.x at 800+ FPS without reflection boxing overhead.
 */
public final class Gfx {
    private Gfx() {}

    private static boolean ready, scaleOk;
    private static boolean legacy;          // true = MatrixStack
    private static MethodHandle getMatricesMH, pushMH, popMH, scaleMH, translateMH;

    private static void init() {
        if (ready) return;
        ready = true;
        try {
            MethodHandles.Lookup lk = MethodHandles.publicLookup();
            for (Method m : DrawContext.class.getMethods()) {
                if (m.getParameterCount() == 0 && m.getReturnType() == MatrixStack.class) {
                    getMatricesMH = lk.unreflect(m).asType(MethodType.methodType(Object.class, DrawContext.class));
                    legacy = true;
                    break;
                }
            }
            if (getMatricesMH == null) {
                for (Method m : DrawContext.class.getMethods()) {
                    if (m.getParameterCount() == 0 && m.getReturnType().getName().equals("org.joml.Matrix3x2fStack")) {
                        getMatricesMH = lk.unreflect(m).asType(MethodType.methodType(Object.class, DrawContext.class));
                        Class<?> k = m.getReturnType();
                        pushMH = lk.unreflect(k.getMethod("pushMatrix")).asType(MethodType.methodType(void.class, Object.class));
                        popMH = lk.unreflect(k.getMethod("popMatrix")).asType(MethodType.methodType(void.class, Object.class));
                        scaleMH = lk.unreflect(k.getMethod("scale", float.class, float.class))
                                .asType(MethodType.methodType(void.class, Object.class, float.class, float.class));
                        translateMH = lk.unreflect(k.getMethod("translate", float.class, float.class))
                                .asType(MethodType.methodType(void.class, Object.class, float.class, float.class));
                        break;
                    }
                }
            }
            scaleOk = getMatricesMH != null;
        } catch (Throwable t) {
            SoloClient.LOG.warn("HUD scaling is unavailable on this Minecraft version: {}", t.toString());
            scaleOk = false;
        }
        if (!scaleOk) SoloClient.LOG.warn("HUD size setting is ignored on this Minecraft version.");
    }

    public static boolean canScale() {
        init();
        return scaleOk;
    }

    /** Starts drawing at scale s. Call pop() afterwards (use try/finally). */
    public static void pushScale(DrawContext c, float s) {
        init();
        if (!scaleOk) return;
        try {
            Object st = getMatricesMH.invokeExact(c);
            if (legacy) {
                MatrixStack ms = (MatrixStack) st;
                ms.push();
                ms.scale(s, s, 1f);
            } else {
                pushMH.invokeExact(st);
                scaleMH.invokeExact(st, s, s);
            }
        } catch (Throwable t) {
            scaleOk = false;
            SoloClient.LOG.warn("HUD scaling switched off: {}", t.toString());
        }
    }

    /** Pushes a scale + Y shift anchored at (anchorX, anchorY). Call pop() only when true. */
    public static boolean pushTransform(DrawContext c, float anchorX, float anchorY, float dy, float s) {
        init();
        if (!scaleOk || c == null) return false;
        try {
            Object st = getMatricesMH.invokeExact(c);
            if (legacy) {
                MatrixStack ms = (MatrixStack) st;
                ms.push();
                ms.translate(anchorX, anchorY + dy, 0f);
                ms.scale(s, s, 1f);
                ms.translate(-anchorX, -anchorY, 0f);
            } else if (translateMH != null) {
                pushMH.invokeExact(st);
                translateMH.invokeExact(st, anchorX, anchorY + dy);
                scaleMH.invokeExact(st, s, s);
                translateMH.invokeExact(st, -anchorX, -anchorY);
            } else {
                return false;
            }
            return true;
        } catch (Throwable t) {
            return false;
        }
    }

    public static void pop(DrawContext c) {
        init();
        if (!scaleOk) return;
        try {
            Object st = getMatricesMH.invokeExact(c);
            if (legacy) ((MatrixStack) st).pop();
            else popMH.invokeExact(st);
        } catch (Throwable t) {
            scaleOk = false;
            SoloClient.LOG.warn("HUD scaling switched off: {}", t.toString());
        }
    }

    private static Object keyCategory;

    /** Creates a key binding on any version (the category argument changed type in 1.21.9). */
    public static KeyBinding newKey(String translationKey, int code) {
        try {
            Constructor<?> ctor = null;
            for (Constructor<?> k : KeyBinding.class.getConstructors()) {
                Class<?>[] p = k.getParameterTypes();
                if (p.length == 4 && p[0] == String.class && p[1] == InputUtil.Type.class && p[2] == int.class) ctor = k;
            }
            if (ctor == null) throw new IllegalStateException("no matching KeyBinding constructor");
            Class<?> cat = ctor.getParameterTypes()[3];
            Object catObj = keyCategory;
            if (catObj == null) {
                if (cat == String.class) {
                    catObj = "key.category.solocraft.main";
                } else {
                    for (Method m : cat.getMethods()) {
                        Class<?>[] p = m.getParameterTypes();
                        if (Modifier.isStatic(m.getModifiers()) && p.length == 1 && p[0] == Identifier.class && m.getReturnType() == cat) {
                            catObj = m.invoke(null, Identifier.of("solocraft", "main"));
                            break;
                        }
                    }
                    if (catObj == null) {
                        for (var f : cat.getFields()) {
                            if (Modifier.isStatic(f.getModifiers()) && f.getType() == cat) { catObj = f.get(null); break; }
                        }
                    }
                }
                if (catObj != null) keyCategory = catObj;
            }
            if (catObj == null) throw new IllegalStateException("no key category available");
            return (KeyBinding) ctor.newInstance(translationKey, InputUtil.Type.KEYSYM, code, catObj);
        } catch (Throwable t) {
            SoloClient.LOG.error("Could not create the key binding '{}': {}", translationKey, t.toString());
            return null;
        }
    }

    // ---------- text ----------
    // DrawContext.drawText returned an int up to 1.21.5 and returns nothing from 1.21.6. Resolved once into
    // exact MethodHandles (void return discards int cleanly) so every frame has zero reflection boxing.
    private static MethodHandle textStringMH, textOrderedMH;
    private static boolean textInit;

    private static void initText() {
        if (textInit) return;
        textInit = true;
        try {
            MethodHandles.Lookup lk = MethodHandles.publicLookup();
            for (Method m : DrawContext.class.getMethods()) {
                Class<?>[] p = m.getParameterTypes();
                if (p.length == 6 && p[0] == TextRenderer.class && p[2] == int.class && p[3] == int.class
                        && p[4] == int.class && p[5] == boolean.class) {
                    if (p[1] == String.class) {
                        textStringMH = lk.unreflect(m).asType(MethodType.methodType(
                                void.class, DrawContext.class, TextRenderer.class, String.class,
                                int.class, int.class, int.class, boolean.class));
                    } else if (p[1] == OrderedText.class) {
                        textOrderedMH = lk.unreflect(m).asType(MethodType.methodType(
                                void.class, DrawContext.class, TextRenderer.class, OrderedText.class,
                                int.class, int.class, int.class, boolean.class));
                    }
                }
            }
        } catch (Throwable t) {
            SoloClient.LOG.warn("Text MethodHandle lookup failed: {}", t.toString());
        }
    }

    private static final java.util.Map<Class<?>, java.lang.reflect.Field> RAW = new java.util.HashMap<>();

    /** The single settable Object field of a SimpleOption: lets us store values the slider would reject. */
    private static java.lang.reflect.Field rawField(Object opt) {
        return RAW.computeIfAbsent(opt.getClass(), k -> {
            for (java.lang.reflect.Field f : k.getDeclaredFields()) {
                if (!Modifier.isStatic(f.getModifiers()) && !Modifier.isFinal(f.getModifiers()) && f.getType() == Object.class) {
                    f.setAccessible(true);
                    return f;
                }
            }
            return null;
        });
    }

    public static Object rawGet(Object opt) throws Exception {
        java.lang.reflect.Field f = rawField(opt);
        if (f == null) throw new IllegalStateException("option value not reachable");
        return f.get(opt);
    }

    public static void rawSet(Object opt, Object v) throws Exception {
        java.lang.reflect.Field f = rawField(opt);
        if (f == null) throw new IllegalStateException("option value not reachable");
        f.set(opt, v);
    }

    private static MethodHandle overlayMH;
    private static boolean overlayTried;

    /**
     * Draws the stack count and durability bar of an item. Only the 5-argument form (text renderer, stack, x, y,
     * count text) is used: the 4-argument form with the same shape can be the item *tooltip* (a black box with the
     * item name), so it is never called.
     */
    public static void stackOverlay(DrawContext c, TextRenderer tr, net.minecraft.item.ItemStack st, int x, int y) {
        if (!overlayTried) {
            overlayTried = true;
            try {
                MethodHandles.Lookup lk = MethodHandles.publicLookup();
                for (Method m : DrawContext.class.getMethods()) {
                    Class<?>[] p = m.getParameterTypes();
                    if (!Modifier.isStatic(m.getModifiers()) && p.length == 5 && p[0] == TextRenderer.class
                            && p[1] == net.minecraft.item.ItemStack.class && p[2] == int.class && p[3] == int.class
                            && p[4] == String.class) {
                        overlayMH = lk.unreflect(m).asType(MethodType.methodType(
                                void.class, DrawContext.class, TextRenderer.class,
                                net.minecraft.item.ItemStack.class, int.class, int.class, String.class));
                        break;
                    }
                }
            } catch (Throwable ignored) {
                overlayMH = null;
            }
        }
        if (overlayMH != null) {
            try {
                overlayMH.invokeExact(c, tr, st, x, y, (String) null);
                return;
            } catch (Throwable e) {
                overlayMH = null;
            }
        }
        // fallback: draw the count by hand (white, bottom right of the slot)
        int n = st.getCount();
        if (n > 1) {
            String t = String.valueOf(n);
            text(c, tr, t, x + 17 - tr.getWidth(t), y + 9, 0xFFFFFFFF, true);
        }
    }

    private static Method skinGetter, skinDrawer;
    private static boolean skinInit;

    /** Attempts to draw a player head cleanly across 1.20–1.21.11, returning false if unsupported. */
    public static boolean drawPlayerFace(DrawContext c, Object entity, int x, int y, int size) {
        if (!(entity instanceof net.minecraft.entity.player.PlayerEntity)) return false;
        if (!skinInit) {
            skinInit = true;
            try {
                Class<?> drawerCls = Class.forName("net.minecraft.client.gui.PlayerSkinDrawer");
                for (Method gm : entity.getClass().getMethods()) {
                    if (gm.getParameterCount() != 0 || Modifier.isStatic(gm.getModifiers())) continue;
                    String rtName = gm.getReturnType().getName();
                    if (!rtName.contains("Skin")) continue;
                    for (Method dm : drawerCls.getMethods()) {
                        Class<?>[] p = dm.getParameterTypes();
                        if (Modifier.isStatic(dm.getModifiers()) && p.length == 5
                                && p[0] == DrawContext.class && p[1].isAssignableFrom(gm.getReturnType())
                                && p[2] == int.class && p[3] == int.class && p[4] == int.class) {
                            skinGetter = gm;
                            skinDrawer = dm;
                            break;
                        }
                    }
                    if (skinDrawer != null) break;
                }
            } catch (Throwable ignored) {
                skinGetter = null;
                skinDrawer = null;
            }
        }
        if (skinGetter == null || skinDrawer == null) return false;
        try {
            Object skin = skinGetter.invoke(entity);
            if (skin == null) return false;
            skinDrawer.invoke(null, c, skin, x, y, size);
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }

    private static MethodHandle fovMH, camPosMH;
    private static boolean fovInit, camPosInit;

    /** Reads Camera position across 1.20–1.21.11 (getPos renamed to getCameraPos in 1.21.9+). */
    public static net.minecraft.util.math.Vec3d cameraPos(net.minecraft.client.render.Camera cam) {
        if (cam == null) return null;
        if (!camPosInit) {
            camPosInit = true;
            try {
                MethodHandles.Lookup lk = MethodHandles.publicLookup();
                for (Method m : cam.getClass().getMethods()) {
                    if (!Modifier.isStatic(m.getModifiers()) && m.getParameterCount() == 0
                            && m.getReturnType() == net.minecraft.util.math.Vec3d.class) {
                        camPosMH = lk.unreflect(m).asType(MethodType.methodType(
                                net.minecraft.util.math.Vec3d.class, net.minecraft.client.render.Camera.class));
                        break;
                    }
                }
            } catch (Throwable ignored) {
                camPosMH = null;
            }
        }
        if (camPosMH != null) {
            try {
                return (net.minecraft.util.math.Vec3d) camPosMH.invokeExact(cam);
            } catch (Throwable ignored) {
                camPosMH = null;
            }
        }
        return null;
    }

    /** Reads effective camera FOV (including Zoom/Sprint effects), with safe options fallback. */
    public static float currentFov(net.minecraft.client.MinecraftClient mc, net.minecraft.client.render.Camera cam, float tickDelta) {
        if (!fovInit && mc.gameRenderer != null) {
            fovInit = true;
            try {
                MethodHandles.Lookup lk = MethodHandles.lookup();
                for (Method m : mc.gameRenderer.getClass().getDeclaredMethods()) {
                    Class<?>[] p = m.getParameterTypes();
                    if (p.length == 3 && p[0] == net.minecraft.client.render.Camera.class
                            && p[1] == float.class && p[2] == boolean.class
                            && (m.getReturnType() == float.class || m.getReturnType() == double.class)) {
                        m.setAccessible(true);
                        fovMH = lk.unreflect(m).asType(MethodType.methodType(
                                double.class, net.minecraft.client.render.GameRenderer.class,
                                net.minecraft.client.render.Camera.class, float.class, boolean.class));
                        break;
                    }
                }
            } catch (Throwable ignored) {
                fovMH = null;
            }
        }
        if (fovMH != null && mc.gameRenderer != null && cam != null) {
            try {
                double v = (double) fovMH.invokeExact(mc.gameRenderer, cam, tickDelta, true);
                return (float) v;
            } catch (Throwable ignored) {
                fovMH = null;
            }
        }
        try {
            Object v = rawGet(mc.options.getFov());
            if (v instanceof Number n) return n.floatValue();
        } catch (Throwable ignored) {}
        return 70f;
    }

    public static void border(DrawContext c, int x, int y, int w, int h, int color) {
        c.fill(x, y, x + w, y + 1, color);
        c.fill(x, y + h - 1, x + w, y + h, color);
        c.fill(x, y + 1, x + 1, y + h - 1, color);
        c.fill(x + w - 1, y + 1, x + w, y + h - 1, color);
    }

    private static boolean logoLoaded;
    private static int logoSize;
    private static int[] logoPixels;

    /**
     * Draws the launcher's actual PNG icon (assets/solocraft-client/icon.png) via run-length-coalesced
     * pixel fills so it works identically on every Minecraft version (1.20–1.21.11) with zero texture API drift.
     */
    public static boolean drawLogo(DrawContext c, int x, int y, int size) {
        if (!logoLoaded || logoSize != size) {
            logoLoaded = true;
            logoSize = size;
            logoPixels = null;
            try (java.io.InputStream in = SoloClient.class.getResourceAsStream("/assets/solocraft-client/icon.png")) {
                if (in != null) {
                    java.awt.image.BufferedImage src = javax.imageio.ImageIO.read(in);
                    if (src != null) {
                        java.awt.image.BufferedImage dst = new java.awt.image.BufferedImage(size, size, java.awt.image.BufferedImage.TYPE_INT_ARGB);
                        java.awt.Graphics2D g = dst.createGraphics();
                        g.setRenderingHint(java.awt.RenderingHints.KEY_INTERPOLATION, java.awt.RenderingHints.VALUE_INTERPOLATION_BICUBIC);
                        g.setRenderingHint(java.awt.RenderingHints.KEY_ANTIALIASING, java.awt.RenderingHints.VALUE_ANTIALIAS_ON);
                        g.drawImage(src, 0, 0, size, size, null);
                        g.dispose();
                        int[] px = new int[size * size];
                        for (int py = 0; py < size; py++) {
                            for (int pxi = 0; pxi < size; pxi++) {
                                boolean corner = (pxi == 0 || pxi == size - 1) && (py == 0 || py == size - 1);
                                px[py * size + pxi] = corner ? 0 : dst.getRGB(pxi, py);
                            }
                        }
                        logoPixels = px;
                    }
                }
            } catch (Throwable t) {
                SoloClient.LOG.warn("Could not load launcher logo into menu: {}", t.toString());
            }
        }
        int[] px = logoPixels;
        if (px == null) return false;
        for (int py = 0; py < size; py++) {
            int rowOff = py * size;
            int runX = 0;
            int runCol = 0;
            for (int pxi = 0; pxi < size; pxi++) {
                int col = px[rowOff + pxi];
                if (((col >>> 24) & 0xFF) < 20) col = 0;
                if (col != runCol) {
                    if (runCol != 0) c.fill(x + runX, y + py, x + pxi, y + py + 1, runCol);
                    runCol = col;
                    runX = pxi;
                }
            }
            if (runCol != 0) c.fill(x + runX, y + py, x + size, y + py + 1, runCol);
        }
        return true;
    }

    public static void text(DrawContext c, TextRenderer tr, String s, int x, int y, int color, boolean shadow) {
        initText();
        if (textStringMH == null) throw new IllegalStateException("text drawing is not available on this Minecraft version");
        try {
            textStringMH.invokeExact(c, tr, s, x, y, color, shadow);
        } catch (Throwable t) {
            if (t instanceof RuntimeException re) throw re;
            throw new RuntimeException(t);
        }
    }

    public static void text(DrawContext c, TextRenderer tr, OrderedText s, int x, int y, int color, boolean shadow) {
        initText();
        if (textOrderedMH == null) throw new IllegalStateException("text drawing is not available on this Minecraft version");
        try {
            textOrderedMH.invokeExact(c, tr, s, x, y, color, shadow);
        } catch (Throwable t) {
            if (t instanceof RuntimeException re) throw re;
            throw new RuntimeException(t);
        }
    }
}
