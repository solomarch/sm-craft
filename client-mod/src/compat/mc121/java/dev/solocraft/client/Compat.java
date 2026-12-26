package dev.solocraft.client;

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
}
