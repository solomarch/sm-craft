package dev.smcraft.client.mixin;

import dev.smcraft.client.Hud;
import dev.smcraft.client.HudEditorScreen;
import dev.smcraft.client.MenuScreen;
import dev.smcraft.client.SmTitleScreen;
import dev.smcraft.client.SplashGuard;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.screen.Screen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Replaces vanilla dirt/blur backdrops on deeper menus (Options, World Select, Multiplayer,
 * Video Settings) with SM Craft's Pure OLED #000000 / #060608 glass backdrop (non-modpack only).
 */
@Mixin(Screen.class)
public abstract class ScreenBackgroundMixin {
    @Inject(method = "renderBackground(Lnet/minecraft/client/gui/DrawContext;)V", at = @At("HEAD"), cancellable = true, require = 0)
    private void smcraft$oledBg1201(DrawContext c, CallbackInfo ci) {
        drawOledBackdrop(c, ci);
    }

    @Inject(method = "renderBackground(Lnet/minecraft/client/gui/DrawContext;IIF)V", at = @At("HEAD"), cancellable = true, require = 0)
    private void smcraft$oledBgModern(DrawContext c, int mouseX, int mouseY, float delta, CallbackInfo ci) {
        drawOledBackdrop(c, ci);
    }

    private void drawOledBackdrop(DrawContext c, CallbackInfo ci) {
        if (!SplashGuard.shouldShow() || c == null) return;
        Object self = this;
        if (self instanceof MenuScreen || self instanceof HudEditorScreen || self instanceof SmTitleScreen) {
            return;
        }
        Screen screen = (Screen) self;
        MinecraftClient mc = MinecraftClient.getInstance();
        boolean inWorld = mc != null && mc.world != null;
        int top = inWorld ? 0xD8000000 : 0xFF000000;
        int bot = inWorld ? 0xEC060608 : 0xFF060608;
        c.fillGradient(0, 0, screen.width, screen.height, top, bot);
        Hud.glassPanel(c, 8, 8, Math.max(40, screen.width - 16), Math.max(40, screen.height - 16), 0x440C0C10, 0x1FFFFFFF);
        ci.cancel();
    }
}
