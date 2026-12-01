package dev.solocraft.client.mixin;

import dev.solocraft.client.Config;
import dev.solocraft.client.Features;
import net.minecraft.client.gui.hud.BossBarHud;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Bossbar Tweaks: optionally hides the bossbar HUD overlay. */
@Mixin(BossBarHud.class)
public abstract class BossBarHudMixin {
    @Inject(method = "render", at = @At("HEAD"), cancellable = true, require = 0)
    private void solocraft$render(CallbackInfo ci) {
        if (Features.bossbarTweaksOn && Config.get().hideBossbar) {
            ci.cancel();
        }
    }
}
