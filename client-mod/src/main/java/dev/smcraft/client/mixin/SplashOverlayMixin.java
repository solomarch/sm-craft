package dev.smcraft.client.mixin;

import dev.smcraft.client.SplashGuard;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.screen.SplashOverlay;
import net.minecraft.util.Util;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Renders the SM Craft Obsidian OLED loading overlay on non-modpack instances. */
@Mixin(SplashOverlay.class)
public abstract class SplashOverlayMixin {
    @Shadow
    private float progress;

    @Shadow
    private long reloadCompleteTime;

    @Inject(method = "render", at = @At("TAIL"), require = 0)
    private void smcraft$renderSplash(DrawContext context, int mouseX, int mouseY, float delta, CallbackInfo ci) {
        if (!SplashGuard.shouldShow() || context == null) return;
        float alpha = 1.0f;
        if (reloadCompleteTime > -1L) {
            float elapsed = (Util.getMeasuringTimeMs() - reloadCompleteTime) / 500.0f;
            alpha = Math.max(0.0f, 1.0f - elapsed);
        }
        SplashGuard.render(context, context.getScaledWindowWidth(), context.getScaledWindowHeight(), progress, alpha);
    }
}
