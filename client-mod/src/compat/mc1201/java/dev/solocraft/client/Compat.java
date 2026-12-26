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
        if (!isShulkerBox(stack)) return List.of();
        try {
            net.minecraft.nbt.NbtCompound tag = stack.getSubNbt("BlockEntityTag");
            if (tag == null || !tag.contains("Items", net.minecraft.nbt.NbtElement.LIST_TYPE)) return List.of();
            net.minecraft.nbt.NbtList itemsTag = tag.getList("Items", net.minecraft.nbt.NbtElement.COMPOUND_TYPE);
            net.minecraft.util.collection.DefaultedList<ItemStack> list = net.minecraft.util.collection.DefaultedList.ofSize(27, ItemStack.EMPTY);
            for (int i = 0; i < itemsTag.size(); i++) {
                net.minecraft.nbt.NbtCompound itemNbt = itemsTag.getCompound(i);
                int slot = itemNbt.getByte("Slot") & 255;
                if (slot < list.size()) {
                    list.set(slot, ItemStack.fromNbt(itemNbt));
                }
            }
            return list;
        } catch (Throwable ignored) {
            return List.of();
        }
    }

    public static void applyScoreboardNumbers(MinecraftClient mc, boolean hideNumbers) {}

    public static float tickDelta(MinecraftClient mc, net.minecraft.client.render.Camera cam) {
        return mc != null ? mc.getTickDelta() : 1.0f;
    }

    public static List<String> enabledPackIds(MinecraftClient mc) {
        if (mc == null || mc.getResourcePackManager() == null) return List.of();
        try {
            return List.copyOf(mc.getResourcePackManager().getEnabledNames());
        } catch (Throwable ignored) {
            return List.of();
        }
    }
}
