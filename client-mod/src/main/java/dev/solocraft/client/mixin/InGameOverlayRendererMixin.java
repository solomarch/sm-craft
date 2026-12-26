package dev.solocraft.client.mixin;

import dev.solocraft.client.Config;
import dev.solocraft.client.Features;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.hud.InGameOverlayRenderer;
import net.minecraft.client.render.VertexConsumerProvider;
import net.minecraft.client.texture.Sprite;
import net.minecraft.client.util.math.MatrixStack;
import net.minecraft.entity.effect.StatusEffects;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Low Fire: lowers and scales the first-person burning overlay, and optionally hides it
 * completely when protected by Fire Resistance.
 * Includes both 1.21-1.21.4 (2-arg) and 1.21.5-1.21.11 (3-arg with Sprite) targets.
 */
@Mixin(InGameOverlayRenderer.class)
public abstract class InGameOverlayRendererMixin {
    private static final ThreadLocal<MatrixStack> PUSHED = new ThreadLocal<>();

    @Inject(method = "renderFireOverlay", at = @At("HEAD"), cancellable = true, require = 0)
    private static void solocraft$fireHeadLegacy(MatrixStack matrices, VertexConsumerProvider consumers, CallbackInfo ci) {
        pushFire(matrices, ci);
    }

    @Inject(
            method = "method_23070(Lnet/minecraft/class_4587;Lnet/minecraft/class_4597;Lnet/minecraft/class_1058;)V",
            remap = false,
            at = @At("HEAD"),
            cancellable = true,
            require = 0)
    private static void solocraft$fireHeadModern(
            MatrixStack matrices, VertexConsumerProvider consumers, Sprite sprite, CallbackInfo ci) {
        pushFire(matrices, ci);
    }

    @Inject(method = "renderFireOverlay", at = @At("RETURN"), require = 0)
    private static void solocraft$fireReturnLegacy(CallbackInfo ci) {
        popFire();
    }

    @Inject(
            method = "method_23070(Lnet/minecraft/class_4587;Lnet/minecraft/class_4597;Lnet/minecraft/class_1058;)V",
            remap = false,
            at = @At("RETURN"),
            require = 0)
    private static void solocraft$fireReturnModern(CallbackInfo ci) {
        popFire();
    }

    private static void pushFire(MatrixStack matrices, CallbackInfo ci) {
        // Clear any stale state left by a previously aborted render call before checking.
        PUSHED.remove();
        if (!Features.lowFireOn) return;
        Config cfg = Config.get();
        if (cfg.hideFireWithRes) {
            MinecraftClient mc = MinecraftClient.getInstance();
            if (mc != null && mc.player != null && mc.player.hasStatusEffect(StatusEffects.FIRE_RESISTANCE)) {
                ci.cancel();
                return;
            }
        }
        if (matrices != null) {
            matrices.push();
            matrices.translate(0.0f, -cfg.fireOffset, 0.0f);
            if (cfg.fireScale < 0.99f) {
                matrices.scale(1.0f, cfg.fireScale, 1.0f);
            }
            PUSHED.set(matrices);
        }
    }

    private static void popFire() {
        MatrixStack m = PUSHED.get();
        PUSHED.remove();
        if (m != null) {
            try {
                m.pop();
            } catch (IllegalStateException ignored) {}
        }
    }
}
