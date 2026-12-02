package dev.solocraft.client.mixin;

import dev.solocraft.client.Features;
import net.minecraft.client.render.Camera;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Invoker;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyArgs;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.invoke.arg.Args;

/**
 * Free Look. The camera is orbited around the player's head: the free-look angles are used when the game places the
 * camera (so the third-person position follows them) and again at the end as a safety net.
 * Supports 1.21-1.21.8 (BlockView first param) and 1.21.9-1.21.11 (World first param).
 */
@Mixin(Camera.class)
public abstract class CameraMixin {
    @Invoker("setRotation")
    protected abstract void solocraft$setRotation(float yaw, float pitch);

    @ModifyArgs(method = "update", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/render/Camera;setRotation(FF)V"), require = 0)
    private void solocraft$anglesLegacy(Args args) {
        if (Features.freeActive) {
            args.set(0, Features.freeYaw);
            args.set(1, Features.freePitch);
        }
    }

    @ModifyArgs(
            method = "method_19321(Lnet/minecraft/class_1937;Lnet/minecraft/class_1297;ZZF)V",
            remap = false,
            at = @At(value = "INVOKE", target = "Lnet/minecraft/class_4184;method_19325(FF)V", remap = false),
            require = 0)
    private void solocraft$anglesModern(Args args) {
        if (Features.freeActive) {
            args.set(0, Features.freeYaw);
            args.set(1, Features.freePitch);
        }
    }

    @Inject(method = "update", at = @At("TAIL"), require = 0)
    private void solocraft$freeLookLegacy(CallbackInfo ci) {
        if (Features.freeActive) solocraft$setRotation(Features.freeYaw, Features.freePitch);
    }

    @Inject(
            method = "method_19321(Lnet/minecraft/class_1937;Lnet/minecraft/class_1297;ZZF)V",
            remap = false,
            at = @At("TAIL"),
            require = 0)
    private void solocraft$freeLookModern(CallbackInfo ci) {
        if (Features.freeActive) solocraft$setRotation(Features.freeYaw, Features.freePitch);
    }
}
