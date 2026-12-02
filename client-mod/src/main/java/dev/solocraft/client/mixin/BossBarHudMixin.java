package dev.solocraft.client.mixin;

import dev.solocraft.client.Config;
import dev.solocraft.client.Features;
import dev.solocraft.client.Gfx;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.hud.BossBarHud;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Bossbar Tweaks: hide completely, rescale, or reposition server bossbars cleanly. */
@Mixin(BossBarHud.class)
public abstract class BossBarHudMixin {
    private static final ThreadLocal<Boolean> PUSHED = new ThreadLocal<>();

    @Inject(method = "render", at = @At("HEAD"), cancellable = true, require = 0)
    private void solocraft$renderHead(DrawContext context, CallbackInfo ci) {
        if (!Features.bossbarTweaksOn) return;
        Config cfg = Config.get();
        if (cfg.hideBossbar) {
            ci.cancel();
            return;
        }
        if (context != null && (Math.abs(cfg.bossbarScale - 1.0f) > 0.01f || cfg.bossbarOffsetY != 0)) {
            if (Gfx.pushTransform(context, context.getScaledWindowWidth() * 0.5f, 0.0f, cfg.bossbarOffsetY, cfg.bossbarScale)) {
                PUSHED.set(Boolean.TRUE);
            }
        }
    }

    @Inject(method = "render", at = @At("RETURN"), require = 0)
    private void solocraft$renderReturn(DrawContext context, CallbackInfo ci) {
        if (Boolean.TRUE.equals(PUSHED.get())) {
            PUSHED.remove();
            Gfx.pop(context);
        }
    }
}
