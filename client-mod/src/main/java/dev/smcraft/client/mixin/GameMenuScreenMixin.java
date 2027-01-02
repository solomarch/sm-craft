package dev.smcraft.client.mixin;

import dev.smcraft.client.Gfx;
import dev.smcraft.client.Hud;
import dev.smcraft.client.MenuScreen;
import dev.smcraft.client.SplashGuard;
import net.fabricmc.fabric.api.client.screen.v1.Screens;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.screen.GameMenuScreen;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.widget.ButtonWidget;
import net.minecraft.text.Text;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Pure OLED Glass pause menu overlay and SM Craft Settings shortcut (non-modpack only). */
@Mixin(GameMenuScreen.class)
public abstract class GameMenuScreenMixin {
    @Inject(method = "init", at = @At("RETURN"), require = 0)
    private void smcraft$addSettingsBtn(CallbackInfo ci) {
        if (!SplashGuard.shouldShow()) return;
        Screen self = (Screen) (Object) this;
        var buttons = Screens.getButtons(self);
        int x = self.width / 2 - 102;
        int y = self.height / 4 + 144;
        buttons.add(ButtonWidget.builder(Text.literal("SM Craft Settings"), b -> {
            MinecraftClient mc = MinecraftClient.getInstance();
            if (mc != null) mc.setScreen(new MenuScreen());
        }).dimensions(x, y, 204, 20).build());
    }

    @Inject(method = "render", at = @At("HEAD"), require = 0)
    private void smcraft$pauseHeader(DrawContext c, int mouseX, int mouseY, float delta, CallbackInfo ci) {
        if (!SplashGuard.shouldShow() || c == null) return;
        Screen self = (Screen) (Object) this;
        c.fillGradient(0, 0, self.width, self.height, 0xD8000000, 0xEA060608);
        int pw = 176, ph = 24;
        int px = (self.width - pw) / 2, py = 14;
        Hud.glassPanel(c, px, py, pw, ph, 0xEC0C0C10, 0x1FFFFFFF);
        Gfx.drawLogo(c, px + 8, py + 4, 16);
        MinecraftClient mc = MinecraftClient.getInstance();
        if (mc != null && mc.textRenderer != null) {
            Gfx.text(c, mc.textRenderer, "SM CRAFT  ·  PAUSED", px + 30, py + 8, 0xFFF8FAFC, false);
        }
    }
}
