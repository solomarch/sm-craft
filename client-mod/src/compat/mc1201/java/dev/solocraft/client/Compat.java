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
}
