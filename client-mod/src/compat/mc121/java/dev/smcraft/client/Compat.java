package dev.smcraft.client;

import java.util.Collections;
import java.util.List;
import java.util.Set;
import java.util.WeakHashMap;
import net.minecraft.block.ShulkerBoxBlock;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.component.DataComponentTypes;
import net.minecraft.component.type.ContainerComponent;
import net.minecraft.entity.effect.StatusEffectInstance;
import net.minecraft.item.BlockItem;
import net.minecraft.item.ItemStack;
import net.minecraft.scoreboard.ScoreboardDisplaySlot;
import net.minecraft.scoreboard.ScoreboardObjective;
import net.minecraft.scoreboard.number.BlankNumberFormat;
import net.minecraft.scoreboard.number.NumberFormat;
import net.minecraft.util.collection.DefaultedList;

/** Differences for Minecraft 1.21 - 1.21.11. */
public final class Compat {
    private static final Set<ScoreboardObjective> OVERRIDDEN_OBJECTIVES =
            Collections.newSetFromMap(new WeakHashMap<>());
    private static final WeakHashMap<ScoreboardObjective, NumberFormat> SAVED_FORMATS =
            new WeakHashMap<>();

    private Compat() {}

    public static String effectName(StatusEffectInstance e) {
        return e.getEffectType().value().getName().getString();
    }

    public static int effectColor(StatusEffectInstance e) {
        try {
            return 0xFF000000 | e.getEffectType().value().getColor();
        } catch (Throwable ignored) {
            return 0xFF38BDF8;
        }
    }

    public static boolean effectHelpful(StatusEffectInstance e) {
        try {
            return e.getEffectType().value().isBeneficial();
        } catch (Throwable ignored) {
            return true;
        }
    }

    public static void menuBackground(Screen s, DrawContext c) {}

    public static boolean isShulkerBox(ItemStack stack) {
        return stack != null
                && !stack.isEmpty()
                && stack.getItem() instanceof BlockItem bi
                && bi.getBlock() instanceof ShulkerBoxBlock;
    }

    public static List<ItemStack> shulkerItems(ItemStack stack) {
        if (!isShulkerBox(stack)) return List.of();
        try {
            ContainerComponent cc = stack.get(DataComponentTypes.CONTAINER);
            if (cc == null) return List.of();
            DefaultedList<ItemStack> list = DefaultedList.ofSize(27, ItemStack.EMPTY);
            cc.copyTo(list);
            return list;
        } catch (Throwable ignored) {
            return List.of();
        }
    }

    public static void applyScoreboardNumbers(MinecraftClient mc, boolean hideNumbers) {
        if (mc == null || mc.world == null) return;
        ScoreboardObjective obj = mc.world.getScoreboard().getObjectiveForSlot(ScoreboardDisplaySlot.SIDEBAR);
        if (obj == null) return;
        if (hideNumbers) {
            if (obj.getNumberFormat() != BlankNumberFormat.INSTANCE) {
                SAVED_FORMATS.put(obj, obj.getNumberFormat());
                OVERRIDDEN_OBJECTIVES.add(obj);
                obj.setNumberFormat(BlankNumberFormat.INSTANCE);
            }
        } else if (OVERRIDDEN_OBJECTIVES.remove(obj)) {
            obj.setNumberFormat(SAVED_FORMATS.remove(obj));
        }
    }

    public static float tickDelta(MinecraftClient mc, net.minecraft.client.render.Camera cam) {
        return cam != null ? cam.getLastTickDelta() : 1.0f;
    }

    public static List<String> enabledPackIds(MinecraftClient mc) {
        if (mc == null || mc.getResourcePackManager() == null) return List.of();
        try {
            return List.copyOf(mc.getResourcePackManager().getEnabledIds());
        } catch (Throwable ignored) {
            return List.of();
        }
    }

    private static net.minecraft.util.Identifier logoTex;
    private static boolean drawInit;
    private static java.lang.reflect.Method drawTex10;
    private static java.lang.reflect.Method drawTex9;
    private static java.util.function.Function<net.minecraft.util.Identifier, net.minecraft.client.render.RenderLayer> guiLayerFn;

    private static void initDrawTexture() {
        if (drawInit) return;
        drawInit = true;
        try {
            Class<?> idCls = net.minecraft.util.Identifier.class;
            Class<?> fnCls = java.util.function.Function.class;
            for (java.lang.reflect.Method m : DrawContext.class.getMethods()) {
                Class<?>[] p = m.getParameterTypes();
                if (p.length == 10 && p[0] == fnCls && p[1] == idCls
                        && p[2] == int.class && p[3] == int.class
                        && p[4] == float.class && p[5] == float.class
                        && p[6] == int.class && p[7] == int.class
                        && p[8] == int.class && p[9] == int.class) {
                    drawTex10 = m;
                    break;
                }
                if (drawTex9 == null && p.length == 9 && p[0] == idCls
                        && p[1] == int.class && p[2] == int.class
                        && p[3] == float.class && p[4] == float.class
                        && p[5] == int.class && p[6] == int.class
                        && p[7] == int.class && p[8] == int.class) {
                    drawTex9 = m;
                }
            }
            if (drawTex10 != null) {
                java.lang.reflect.Method rlMethod = null;
                try {
                    rlMethod = net.minecraft.client.render.RenderLayer.class.getMethod("getGuiTextured", idCls);
                } catch (NoSuchMethodException ignored) {
                    try {
                        rlMethod = net.minecraft.client.render.RenderLayer.class.getMethod("method_62277", idCls);
                    } catch (NoSuchMethodException ignored2) {}
                }
                if (rlMethod != null) {
                    final java.lang.reflect.Method target = rlMethod;
                    guiLayerFn = id -> {
                        try {
                            return (net.minecraft.client.render.RenderLayer) target.invoke(null, id);
                        } catch (Throwable ignored) {
                            return null;
                        }
                    };
                } else {
                    drawTex10 = null;
                }
            }
        } catch (Throwable ignored) {}
    }

    public static boolean drawLogoTexture(DrawContext c, int x, int y, int size) {
        try {
            initDrawTexture();
            if (drawTex10 == null && drawTex9 == null) return false;
            if (logoTex == null) {
                try (java.io.InputStream in = SoloClient.class.getResourceAsStream("/assets/smcraft-client/icon.png")) {
                    if (in == null) return false;
                    net.minecraft.client.texture.NativeImage img = net.minecraft.client.texture.NativeImage.read(in);
                    net.minecraft.client.texture.NativeImageBackedTexture tex =
                            new net.minecraft.client.texture.NativeImageBackedTexture(img);
                    tex.setFilter(true, false);
                    logoTex = net.minecraft.util.Identifier.of("smcraft-client", "logo_smooth");
                    MinecraftClient.getInstance().getTextureManager().registerTexture(logoTex, tex);
                }
            }
            if (drawTex10 != null && guiLayerFn != null) {
                drawTex10.invoke(c, guiLayerFn, logoTex, x, y, 0f, 0f, size, size, size, size);
            } else if (drawTex9 != null) {
                drawTex9.invoke(c, logoTex, x, y, 0f, 0f, size, size, size, size);
            } else {
                return false;
            }
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }
}
