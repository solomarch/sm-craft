// Interactive 3D Minecraft Player Model (drag-to-rotate + pose switcher + scroll sync)
(function () {
  const canvas = document.getElementById("companion3d");
  if (!canvas) return;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  let skinData = null;
  let skinW = 64;
  let skinH = 64;

  const img = new Image();
  img.onload = () => {
    const off = document.createElement("canvas");
    off.width = img.width;
    off.height = img.height;
    const octx = off.getContext("2d");
    octx.drawImage(img, 0, 0);
    skinW = img.width;
    skinH = img.height;
    skinData = octx.getImageData(0, 0, skinW, skinH).data;
  };
  img.src = "media/haka.png";

  let mx = 0;
  let my = 0;
  let dragYaw = 0.25;
  let dragging = false;
  let lastX = 0;
  let pose = "idle"; // idle | walk | wave
  let scrollPhase = 0;

  canvas.style.cursor = "grab";
  canvas.addEventListener("pointerdown", (e) => {
    dragging = true;
    lastX = e.clientX;
    canvas.style.cursor = "grabbing";
    canvas.setPointerCapture?.(e.pointerId);
  });
  window.addEventListener("pointermove", (e) => {
    mx = (e.clientX / Math.max(1, window.innerWidth) - 0.5) * 2;
    my = (e.clientY / Math.max(1, window.innerHeight) - 0.5) * 2;
    if (dragging) {
      dragYaw += (e.clientX - lastX) * 0.012;
      lastX = e.clientX;
    }
  });
  window.addEventListener("pointerup", () => {
    dragging = false;
    canvas.style.cursor = "grab";
  });

  window.addEventListener("scroll", () => {
    scrollPhase = window.scrollY * 0.008;
  }, { passive: true });

  document.querySelectorAll("[data-pose]").forEach((btn) => {
    btn.addEventListener("click", () => {
      pose = btn.dataset.pose || "idle";
      document.querySelectorAll("[data-pose]").forEach((b) => b.classList.toggle("active", b === btn));
    });
  });

  function sample(u, v) {
    if (!skinData) return [220, 220, 220, 255];
    const x = Math.max(0, Math.min(skinW - 1, u | 0));
    const y = Math.max(0, Math.min(skinH - 1, v | 0));
    const idx = (y * skinW + x) * 4;
    return [skinData[idx], skinData[idx + 1], skinData[idx + 2], skinData[idx + 3]];
  }

  function rotX(p, a) { const c = Math.cos(a), s = Math.sin(a); return [p[0], p[1]*c - p[2]*s, p[1]*s + p[2]*c]; }
  function rotY(p, a) { const c = Math.cos(a), s = Math.sin(a); return [p[0]*c + p[2]*s, p[1], -p[0]*s + p[2]*c]; }
  function add(a, b) { return [a[0]+b[0], a[1]+b[1], a[2]+b[2]]; }

  function project(p, cw, ch) {
    const camZ = 52;
    const d = camZ - p[2];
    if (d < 2) return null;
    const scale = (Math.min(cw, ch) * 1.15) / d;
    return [cw * 0.5 + p[0] * scale, ch * 0.54 - (p[1] - 10) * scale, -d];
  }

  const UV_HEAD = [[8,8,8,8],[24,8,8,8],[0,8,8,8],[16,8,8,8],[8,0,8,8],[16,0,8,8]];
  const UV_HAT = [[40,8,8,8],[56,8,8,8],[32,8,8,8],[48,8,8,8],[40,0,8,8],[48,0,8,8]];
  const UV_TORSO = [[20,20,8,12],[32,20,8,12],[16,20,4,12],[28,20,4,12],[20,16,8,4],[28,16,8,4]];
  const UV_JACKET = [[20,36,8,12],[32,36,8,12],[16,36,4,12],[28,36,4,12],[20,32,8,4],[28,32,8,4]];
  const UV_R_ARM = [[44,20,4,12],[52,20,4,12],[40,20,4,12],[48,20,4,12],[44,16,4,4],[48,16,4,4]];
  const UV_L_ARM = [[36,52,4,12],[44,52,4,12],[32,52,4,12],[40,52,4,12],[36,48,4,4],[40,48,4,4]];
  const UV_R_LEG = [[4,20,4,12],[12,20,4,12],[0,20,4,12],[8,20,4,12],[4,16,4,4],[8,16,4,4]];
  const UV_L_LEG = [[20,52,4,12],[28,52,4,12],[16,52,4,12],[24,52,4,12],[20,48,4,4],[24,48,4,4]];

  function emitBox(quads, size, center, xf, uvs, isOverlay, cw, ch) {
    const hx = size[0]*0.5, hy = size[1]*0.5, hz = size[2]*0.5;
    const faces = [
      { orig: [-hx, hy, hz], u: [size[0], 0, 0], v: [0, -size[1], 0], n: [0, 0, 1], uv: uvs[0] },
      { orig: [hx, hy, -hz], u: [-size[0], 0, 0], v: [0, -size[1], 0], n: [0, 0, -1], uv: uvs[1] },
      { orig: [-hx, hy, -hz], u: [0, 0, size[2]], v: [0, -size[1], 0], n: [-1, 0, 0], uv: uvs[2] },
      { orig: [hx, hy, hz], u: [0, 0, -size[2]], v: [0, -size[1], 0], n: [1, 0, 0], uv: uvs[3] },
      { orig: [-hx, hy, -hz], u: [size[0], 0, 0], v: [0, 0, size[2]], n: [0, 1, 0], uv: uvs[4] },
      { orig: [-hx, -hy, hz], u: [size[0], 0, 0], v: [0, 0, -size[2]], n: [0, -1, 0], uv: uvs[5] },
    ];
    for (const f of faces) {
      const wn = xf(f.n, true);
      if (wn[2] <= -0.1) continue;
      const shade = Math.max(0.45, Math.min(1.05, 0.58 + wn[1]*0.16 + wn[2]*0.42));
      const [su, sv, sw, sh] = f.uv;
      const du = [f.u[0]/sw, f.u[1]/sw, f.u[2]/sw];
      const dv = [f.v[0]/sh, f.v[1]/sh, f.v[2]/sh];
      for (let ry = 0; ry < sh; ry++) {
        for (let rx = 0; rx < sw; rx++) {
          const px = sample(su + rx, sv + ry);
          if (isOverlay && px[3] < 24) continue;
          const p00 = xf(add(center, add(f.orig, add([du[0]*rx, du[1]*rx, du[2]*rx], [dv[0]*ry, dv[1]*ry, dv[2]*ry]))), false);
          const p10 = xf(add(center, add(f.orig, add([du[0]*(rx+1), du[1]*(rx+1), du[2]*(rx+1)], [dv[0]*ry, dv[1]*ry, dv[2]*ry]))), false);
          const p11 = xf(add(center, add(f.orig, add([du[0]*(rx+1), du[1]*(rx+1), du[2]*(rx+1)], [dv[0]*(ry+1), dv[1]*(ry+1), dv[2]*(ry+1)]))), false);
          const p01 = xf(add(center, add(f.orig, add([du[0]*rx, du[1]*rx, du[2]*rx], [dv[0]*(ry+1), dv[1]*(ry+1), dv[2]*(ry+1)]))), false);
          const s00 = project(p00, cw, ch), s10 = project(p10, cw, ch), s11 = project(p11, cw, ch), s01 = project(p01, cw, ch);
          if (!s00 || !s10 || !s11 || !s01) continue;
          const z = (s00[2]+s10[2]+s11[2]+s01[2])*0.25 + (isOverlay ? 0.22 : 0);
          quads.push({ pts: [s00, s10, s11, s01], z, c: `rgb(${(px[0]*shade)|0},${(px[1]*shade)|0},${(px[2]*shade)|0})` });
        }
      }
    }
  }

  function render(tMs) {
    const cw = canvas.clientWidth || 280;
    const ch = canvas.clientHeight || 290;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    if (canvas.width !== cw * dpr || canvas.height !== ch * dpr) {
      canvas.width = cw * dpr;
      canvas.height = ch * dpr;
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, cw, ch);

    const t = tMs * 0.001;
    const bodyYaw = dragYaw + Math.sin(t * 0.6) * 0.12;
    const bob = pose === "walk" ? Math.abs(Math.sin(t * 5.0)) * 0.65 : Math.sin(t * 2.2) * 0.3;
    const walkSwing = pose === "walk" ? Math.sin(t * 5.0) * 0.68 : Math.sin(t * 1.8 + scrollPhase) * 0.28;
    const rArmX = pose === "wave" ? -2.4 + Math.sin(t * 7.5) * 0.45 : walkSwing;
    const lArmX = pose === "wave" ? -0.15 : -walkSwing;
    const legSwing = pose === "wave" ? 0.06 : walkSwing * 0.85;

    const rootXf = (p, isVec) => rotY(isVec ? p : [p[0], p[1] + bob, p[2]], bodyYaw);
    const headXf = (p, isVec) => {
      let q = rotX(p, my * 0.22);
      q = rotY(q, mx * 0.36);
      if (!isVec) q = [q[0], q[1] + 20.15 + bob, q[2]];
      return rotY(q, bodyYaw);
    };
    const limbXf = (pivot, ax) => (p, vec) => {
      let q = rotX(p, ax);
      if (!vec) q = [q[0] + pivot[0], q[1] + pivot[1] + bob, q[2] + pivot[2]];
      return rotY(q, bodyYaw);
    };

    const quads = [];
    emitBox(quads, [8, 12, 4], [0, 14, 0], rootXf, UV_TORSO, false, cw, ch);
    emitBox(quads, [8.35, 12.25, 4.4], [0, 14, 0], rootXf, UV_JACKET, true, cw, ch);
    emitBox(quads, [8, 8, 8], [0, 4, 0], headXf, UV_HEAD, false, cw, ch);
    emitBox(quads, [8.85, 8.85, 8.85], [0, 4.45, 0], headXf, UV_HAT, true, cw, ch);
    emitBox(quads, [4, 12, 4], [0, -5, 0], limbXf([-6.3, 19, 0], rArmX), UV_R_ARM, false, cw, ch);
    emitBox(quads, [4, 12, 4], [0, -5, 0], limbXf([6.3, 19, 0], lArmX), UV_L_ARM, false, cw, ch);
    emitBox(quads, [4, 12, 4], [0, -6, 0], limbXf([-2.1, 8, 0], -legSwing), UV_R_LEG, false, cw, ch);
    emitBox(quads, [4, 12, 4], [0, -6, 0], limbXf([2.1, 8, 0], legSwing), UV_L_LEG, false, cw, ch);

    quads.sort((a, b) => a.z - b.z);
    for (const q of quads) {
      ctx.fillStyle = q.c;
      ctx.beginPath();
      ctx.moveTo(q.pts[0][0], q.pts[0][1]);
      ctx.lineTo(q.pts[1][0], q.pts[1][1]);
      ctx.lineTo(q.pts[2][0], q.pts[2][1]);
      ctx.lineTo(q.pts[3][0], q.pts[3][1]);
      ctx.closePath();
      ctx.fill();
    }
    requestAnimationFrame(render);
  }
  requestAnimationFrame(render);
})();
