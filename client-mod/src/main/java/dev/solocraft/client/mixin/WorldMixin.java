package dev.solocraft.client.mixin;

import dev.solocraft.client.Config;
import dev.solocraft.client.Features;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.world.World;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Visual Time & Weather Changer: only affects ClientWorld visuals, never server simulation. */
@Mixin(World.class)
public abstract class WorldMixin {
    @Inject(method = "getTimeOfDay", at = @At("RETURN"), cancellable = true, require = 0)
    private void solocraft$timeOfDay(CallbackInfoReturnable<Long> cir) {
        if (!((Object) this instanceof ClientWorld) || !Features.timeChangerOn) return;
        int mode = Config.get().timeMode;
        if (mode > 0 && mode < Config.TIME_TICKS.length) {
            cir.setReturnValue(Config.TIME_TICKS[mode]);
        }
    }

    @Inject(method = "getRainGradient", at = @At("RETURN"), cancellable = true, require = 0)
    private void solocraft$rainGradient(float delta, CallbackInfoReturnable<Float> cir) {
        if (!((Object) this instanceof ClientWorld) || !Features.weatherChangerOn) return;
        int mode = Config.get().weatherMode;
        if (mode == 1) cir.setReturnValue(0.0f);
        else if (mode == 2 || mode == 3) cir.setReturnValue(1.0f);
    }

    @Inject(method = "getThunderGradient", at = @At("RETURN"), cancellable = true, require = 0)
    private void solocraft$thunderGradient(float delta, CallbackInfoReturnable<Float> cir) {
        if (!((Object) this instanceof ClientWorld) || !Features.weatherChangerOn) return;
        int mode = Config.get().weatherMode;
        if (mode == 1 || mode == 2) cir.setReturnValue(0.0f);
        else if (mode == 3) cir.setReturnValue(1.0f);
    }
}
