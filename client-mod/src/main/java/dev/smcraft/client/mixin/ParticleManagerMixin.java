package dev.smcraft.client.mixin;

import dev.smcraft.client.FrameOptimizer;
import net.minecraft.client.particle.Particle;
import net.minecraft.client.particle.ParticleManager;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Throttles redundant particles during sprint/movement or frame-time spikes to stabilize 1% lows. */
@Mixin(ParticleManager.class)
public abstract class ParticleManagerMixin {
    @Inject(method = "addParticle(Lnet/minecraft/client/particle/Particle;)V", at = @At("HEAD"), cancellable = true, require = 0)
    private void smcraft$throttleParticle(Particle particle, CallbackInfo ci) {
        if (FrameOptimizer.shouldThrottleParticle()) {
            ci.cancel();
        }
    }
}
