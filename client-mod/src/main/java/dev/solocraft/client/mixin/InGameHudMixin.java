package dev.solocraft.client.mixin;

import dev.solocraft.client.Compat;
import dev.solocraft.client.Config;
import dev.solocraft.client.Features;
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
    @Inject(method = "renderCrosshair", at = @At("HEAD"), cancellable = true, require = 0)
    private void solocraft$crosshair(CallbackInfo ci) {
        if (Features.crosshairOn()) ci.cancel();
    }

    @Inject(
            method = "renderScoreboardSidebar(Lnet/minecraft/client/gui/DrawContext;Lnet/minecraft/scoreboard/ScoreboardObjective;)V",
            at = @At("HEAD"),
            cancellable = true,
            require = 0)
    private void solocraft$scoreboard(DrawContext context, ScoreboardObjective objective, CallbackInfo ci) {
        if (!Features.scoreboardTweaksOn) return;
        Config cfg = Config.get();
        if (cfg.hideScoreboard) {
            ci.cancel();
            return;
        }
        Compat.applyScoreboardNumbers(MinecraftClient.getInstance(), cfg.hideScoreNumbers);
    }
}
