package dev.solocraft.client.mixin;

import dev.solocraft.client.Config;
import dev.solocraft.client.Features;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.AbstractClientPlayerEntity;
import net.minecraft.client.render.VertexConsumerProvider;
import net.minecraft.client.render.item.HeldItemRenderer;
import net.minecraft.client.util.math.MatrixStack;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.util.Hand;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Low Shield: lowers first-person shields to reduce screen clutter in combat.
 * Supports 1.21-1.21.8 via standard @Inject and 1.21.9-1.21.11 via argsOnly @ModifyVariable
 * (avoiding OrderedRenderCommandQueue type coupling or @Coerce on @Inject).
 */
@Mixin(HeldItemRenderer.class)
public abstract class HeldItemRendererMixin {
    private static final ThreadLocal<MatrixStack> PUSHED = new ThreadLocal<>();
    private static final ThreadLocal<ItemStack> MODERN_STACK = new ThreadLocal<>();

    @Inject(method = "renderFirstPersonItem", at = @At("HEAD"), require = 0)
    private void solocraft$shieldHeadLegacy(
            AbstractClientPlayerEntity player,
            float tickDelta,
            float pitch,
            Hand hand,
            float swingProgress,
            ItemStack item,
            float equipProgress,
            MatrixStack matrices,
            VertexConsumerProvider vertexConsumers,
            int light,
            CallbackInfo ci) {
        if (Features.lowShieldOn && item != null && item.isOf(Items.SHIELD) && matrices != null && PUSHED.get() == null) {
            float off = Config.get().shieldOffset;
            if (player != null && player.isBlocking()) off *= 0.65f;
            matrices.push();
            matrices.translate(0.0f, -off, 0.0f);
            PUSHED.set(matrices);
        }
    }

    @Inject(method = "renderFirstPersonItem", at = @At("RETURN"), require = 0)
    private void solocraft$shieldReturnLegacy(CallbackInfo ci) {
        MatrixStack m = PUSHED.get();
        if (m != null) {
            PUSHED.remove();
            m.pop();
        }
    }

    @ModifyVariable(
            method = "method_3228(Lnet/minecraft/class_742;FFLnet/minecraft/class_1268;FLnet/minecraft/class_1799;FLnet/minecraft/class_4587;Lnet/minecraft/class_11659;I)V",
            remap = false,
            at = @At("HEAD"),
            argsOnly = true,
            require = 0)
    private ItemStack solocraft$captureItemModern(ItemStack item) {
        if (Features.lowShieldOn) MODERN_STACK.set(item);
        else MODERN_STACK.remove();
        return item;
    }

    @ModifyVariable(
            method = "method_3228(Lnet/minecraft/class_742;FFLnet/minecraft/class_1268;FLnet/minecraft/class_1799;FLnet/minecraft/class_4587;Lnet/minecraft/class_11659;I)V",
            remap = false,
            at = @At(value = "INVOKE", target = "Lnet/minecraft/class_4587;method_22903()V", shift = At.Shift.AFTER),
            argsOnly = true,
            require = 0)
    private MatrixStack solocraft$translateShieldModern(MatrixStack matrices) {
        ItemStack item = MODERN_STACK.get();
        MODERN_STACK.remove();
        if (Features.lowShieldOn && item != null && item.isOf(Items.SHIELD) && matrices != null) {
            float off = Config.get().shieldOffset;
            MinecraftClient mc = MinecraftClient.getInstance();
            if (mc != null && mc.player != null && mc.player.isBlocking()) off *= 0.65f;
            matrices.translate(0.0f, -off, 0.0f);
        }
        return matrices;
    }
}
