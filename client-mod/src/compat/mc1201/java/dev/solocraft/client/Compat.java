package dev.solocraft.client;

import java.util.List;
import net.minecraft.block.ShulkerBoxBlock;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.entity.effect.StatusEffectInstance;
import net.minecraft.item.BlockItem;
import net.minecraft.item.ItemStack;

/** Differences for Minecraft 1.20.1. */
public final class Compat {
    private Compat() {}

    public static String effectName(StatusEffectInstance e) {
        return e.getEffectType().getName().getString();
    }

    public static int effectColor(StatusEffectInstance e) {
        try {
            return 0xFF000000 | e.getEffectType().getColor();
        } catch (Throwable ignored) {
            return 0xFF38BDF8;
        }
    }

    public static boolean effectHelpful(StatusEffectInstance e) {
        try {
            return e.getEffectType().isBeneficial();
        } catch (Throwable ignored) {
            return true;
        }
    }

    /** 1.20.1's Screen.render does not draw a background by itself. */
    public static void menuBackground(Screen s, DrawContext c) {
        s.renderBackground(c);
    }

    public static boolean isShulkerBox(ItemStack stack) {
        return stack != null
                && !stack.isEmpty()
                && stack.getItem() instanceof BlockItem bi
                && bi.getBlock() instanceof ShulkerBoxBlock;
    }

    public static List<ItemStack> shulkerItems(ItemStack stack) {
        return List.of();
    }

    public static void applyScoreboardNumbers(MinecraftClient mc, boolean hideNumbers) {}

    public static float tickDelta(MinecraftClient mc, net.minecraft.client.render.Camera cam) {
        return mc != null ? mc.getTickDelta() : 1.0f;
    }
}
