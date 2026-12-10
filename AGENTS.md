# SM Craft UI & Motion Guidelines

## Design System & Reference Libraries
- **Penumbra (`https://uiverse.io/design/systems/penumbra`)** — Primary visual baseline: deep obsidian atmospheric field (`#080a10`), fine 1px hairline borders, subtle top-edge inset highlights, warm-ivory/bone contrast (`#f3f1eb` / `#e8e5dc`) paired with crisp cyan accent beacons (`#38bdf8`), beacon pill indicators, and tabular metrics.
- **Uiverse (`https://uiverse.io/`)** — Tactile CSS micro-components with crisp focus states and instant hover/active feedback.
- **Jitter (`https://jitter.video/templates/`)** — Kinetic UI motion choreography: `130ms–160ms` `cubic-bezier(0.2, 0, 0, 1)` deceleration curves, non-blank directional entrances (`opacity: 0.72 -> 1` + `5px` glide), and responsive `0.96` active press feedback.
- **Motion Array (`https://motionarray.com/motion-graphics-templates/`)** — Clean typographic hierarchy and crisp dialog/toast reveals.

## Performance & Responsiveness Invariants
1. **Never unmount heavy pages on tab switches** — keep visited tabs mounted in `.main-host` (`tab-on` / `tab-off`) so hardware telemetry, modpack searches, and skin canvases never re-run unnecessarily.
2. **Zero `backdrop-filter` blurs anywhere** — WebKitGTK software/non-DMABUF compositing stalls on framebuffer readbacks; use layered opaque/translucent obsidian surfaces + hairline borders instead.
3. **Avoid `will-change`, CSS `@container`, `filter`, and `scroll-behavior: smooth` on broad containers** — animate only lightweight `transform` and `opacity`, and respect `[data-lite="true"]` and `prefers-reduced-motion: reduce`.
