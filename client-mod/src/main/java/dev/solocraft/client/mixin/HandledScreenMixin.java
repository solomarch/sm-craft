package dev.solocraft.client.mixin;

import dev.solocraft.client.Compat;
import dev.solocraft.client.Config;
import dev.solocraft.client.Features;
import dev.solocraft.client.Gfx;
import dev.solocraft.client.Hud;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.screen.ingame.HandledScreen;
import net.minecraft.item.ItemStack;
import net.minecraft.screen.slot.Slot;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

import java.util.List;

/** Shulker Preview: draws an Obsidian Glass 9x3 inventory grid when hovering a Shulker Box. */
@Mixin(HandledScreen.class)
public abstract class HandledScreenMixin {
    @Shadow protected Slot focusedSlot;

    @Inject(method = "drawMouseoverTooltip", at = @At("TAIL"), require = 0)
    private void solocraft$shulkerPreview(DrawContext context, int x, int y, CallbackInfo ci) {
        if (!Features.shulkerPreviewOn || focusedSlot == null || !focusedSlot.hasStack()) return;
        HandledScreen<?> self = (HandledScreen<?>) (Object) this;
        if (self.getScreenHandler() != null && !self.getScreenHandler().getCursorStack().isEmpty()) return;
        ItemStack stack = focusedSlot.getStack();
        if (!Compat.isShulkerBox(stack)) return;

        List<ItemStack> items = Compat.shulkerItems(stack);
        int filled = 0;
        for (ItemStack it : items) {
            if (!it.isEmpty()) filled++;
        }

        int cols = 9, rows = 3;
        int gw = cols * 18 + 10;
        int gh = rows * 18 + 24;
        int sw = context.getScaledWindowWidth();
        int sh = context.getScaledWindowHeight();

        int px = (x + 12 + gw <= sw - 4 && y - gh - 18 >= 4)
                ? x + 12
                : (x - gw - 10 >= 4 ? x - gw - 10 : Math.max(4, Math.min(sw - gw - 4, x + 12)));
        int py = (px >= x && y - gh - 18 >= 4)
                ? y - gh - 18
                : Math.max(4, Math.min(sh - gh - 4, y - 12));

        Config cfg = Config.get();
        Hud.glassPanel(context, px, py, gw, gh, 0x8C080B10, cfg.accentColor());
        context.fill(px + 2, py + 1, px + gw - 2, py + 2, cfg.accentWithAlpha(0x55));

        String countTag = filled + "/27";
        int countW = Hud.tr().getWidth(countTag);
        String title = stack.getName().getString();
        int maxTitleW = Math.max(24, gw - countW - 18);
        while (title.length() > 3 && Hud.tr().getWidth(title) > maxTitleW) {
            title = title.substring(0, title.length() - 1);
        }
        Gfx.text(context, Hud.tr(), title, px + 6, py + 5, 0xFFF1F5F9, false);
        Gfx.text(context, Hud.tr(), countTag, px + gw - 6 - countW, py + 5, filled == 0 ? 0xFF64748B : cfg.accentColor(), false);

        if (filled == 0) {
            Gfx.text(context, Hud.tr(), "(Empty Shulker Box)", px + 6, py + 28, 0xFF94A3B8, false);
            return;
        }
        for (int i = 0; i < Math.min(27, items.size()); i++) {
            int sx = px + 5 + (i % cols) * 18;
            int sy = py + 18 + (i / cols) * 18;
            ItemStack item = items.get(i);
            Hud.glassPanel(context, sx, sy, 17, 17, item.isEmpty() ? 0x26111724 : 0x5A162033, item.isEmpty() ? 0x16FFFFFF : 0x2AFFFFFF);
            if (!item.isEmpty()) {
                context.drawItem(item, sx + 1, sy + 1);
                Gfx.stackOverlay(context, Hud.tr(), item, sx + 1, sy + 1);
            }
        }
    }
}
