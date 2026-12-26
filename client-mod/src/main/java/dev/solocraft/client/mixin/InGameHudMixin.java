package dev.solocraft.client.mixin;

import dev.solocraft.client.Compat;
import dev.solocraft.client.Config;
import dev.solocraft.client.Features;
import dev.solocraft.client.Gfx;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.hud.InGameHud;
import net.minecraft.scoreboard.ScoreboardObjective;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Crosshair Editor & Scoreboard Tweaks. */
@Mixin(InGameHud.class)
public abstract class InGameHudMixin {
    private static final ThreadLocal<Boolean> SB_PUSHED = new ThreadLocal<>();

    @Inject(method = "renderCrosshair", at = @At("HEAD"), cancellable = true, require = 0)
    private void solocraft$crosshair(CallbackInfo ci) {
        if (Features.crosshairOn()) ci.cancel();
    }

    @Inject(
            method = "renderScoreboardSidebar(Lnet/minecraft/client/gui/DrawContext;Lnet/minecraft/scoreboard/ScoreboardObjective;)V",
            at = @At("HEAD"),
            cancellable = true,
            require = 0)
    private void solocraft$scoreboardHead(DrawContext context, ScoreboardObjective objective, CallbackInfo ci) {
        // Clear any stale flag from a prior aborted render so RETURN cannot pop an unpushed stack.
        SB_PUSHED.remove();
        if (!Features.scoreboardTweaksOn) return;
        Config cfg = Config.get();
        if (cfg.hideScoreboard) {
            ci.cancel();
            return;
        }
        if (context != null && (Math.abs(cfg.scoreboardScale - 1.0f) > 0.01f || cfg.scoreboardOffsetY != 0)) {
            if (Gfx.pushTransform(
                    context,
                    context.getScaledWindowWidth(),
                    context.getScaledWindowHeight() * 0.5f,
                    cfg.scoreboardOffsetY,
                    cfg.scoreboardScale)) {
                SB_PUSHED.set(Boolean.TRUE);
            }
        }
    }

    @Inject(
            method = "renderScoreboardSidebar(Lnet/minecraft/client/gui/DrawContext;Lnet/minecraft/scoreboard/ScoreboardObjective;)V",
            at = @At("RETURN"),
            require = 0)
    private void solocraft$scoreboardReturn(DrawContext context, ScoreboardObjective objective, CallbackInfo ci) {
        Boolean pushed = SB_PUSHED.get();
        SB_PUSHED.remove();
        if (Boolean.TRUE.equals(pushed)) {
            try {
                Gfx.pop(context);
            } catch (IllegalStateException ignored) {}
        }
    }
}
