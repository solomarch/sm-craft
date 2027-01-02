package dev.smcraft.client.mixin;

import dev.smcraft.client.SmTitleScreen;
import dev.smcraft.client.SplashGuard;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.TitleScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Replaces the vanilla TitleScreen with SM Craft's Obsidian OLED home screen on non-modpack instances. */
@Mixin(TitleScreen.class)
public abstract class TitleScreenMixin {
    @Inject(method = "init", at = @At("HEAD"), cancellable = true, require = 0)
    private void smcraft$replaceTitle(CallbackInfo ci) {
        if (!SplashGuard.shouldShow()) return;
        MinecraftClient mc = MinecraftClient.getInstance();
        if (mc != null) {
            mc.setScreen(new SmTitleScreen());
            ci.cancel();
        }
    }
}
