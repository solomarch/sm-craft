// Startup splash
const splash = document.getElementById("splash");
splash?.addEventListener("click", () => splash.classList.add("done"));
window.addEventListener("load", () => {
  setTimeout(() => splash?.classList.add("done"), 950);
});

// Light / Dark theme switch (defaults to Pure OLED Dark)
const toggle = document.getElementById("themeToggle");
const themeIcon = document.getElementById("themeIcon");
toggle?.addEventListener("click", () => {
  const isDark = document.documentElement.getAttribute("data-theme") !== "light";
  const next = isDark ? "light" : "dark";
  document.documentElement.setAttribute("data-theme", next);
  toggle.setAttribute("aria-checked", String(!isDark));
  if (themeIcon) themeIcon.textContent = isDark ? "☀" : "☾";
});

// Scroll-driven walkthrough
const steps = Array.from(document.querySelectorAll(".step-card"));
const stageLabel = document.getElementById("stageLabel");
const stageImg = document.getElementById("stageImg");
const stageViewport = document.getElementById("stageViewport");
const stageProgress = document.getElementById("stageProgress");

const stepConfigs = [
  { label: "01 · System & GPU Detection", transform: "scale(1.22) translate(0%, 8%)", video: false },
  { label: "02 · 144+ Hz Native Render Pacing", transform: "scale(1.28) translate(0%, -6%)", video: false },
  { label: "03 · One-Click Check & Update", transform: "scale(1.26) translate(0%, -26%)", video: false },
  { label: "04 · Live Desktop Capture", transform: "scale(1) translate(0%, 0%)", video: true },
];

let currentStep = 0;
function setStep(idx) {
  currentStep = Math.max(0, Math.min(stepConfigs.length - 1, idx));
  const cfg = stepConfigs[currentStep];
  steps.forEach((s, i) => s.classList.toggle("active", i === currentStep));
  if (stageLabel) stageLabel.textContent = cfg.label;
  if (stageImg) stageImg.style.transform = cfg.transform;
  if (stageViewport) stageViewport.classList.toggle("show-video", cfg.video);
  if (stageProgress) stageProgress.style.width = `${((currentStep + 1) / stepConfigs.length) * 100}%`;
}

steps.forEach((btn, i) => btn.addEventListener("click", () => setStep(i)));
document.getElementById("prevStep")?.addEventListener("click", () => setStep(currentStep - 1));
document.getElementById("nextStep")?.addEventListener("click", () => setStep(currentStep + 1));

if ("IntersectionObserver" in window && steps.length) {
  const stepIo = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) setStep(Number(entry.target.dataset.step || 0));
      });
    },
    { rootMargin: "-35% 0px -45% 0px", threshold: 0.1 }
  );
  steps.forEach((s) => stepIo.observe(s));
}

// Scroll reveals
const reveals = document.querySelectorAll(".reveal");
if ("IntersectionObserver" in window) {
  const io = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("visible");
          io.unobserve(entry.target);
        }
      });
    },
    { threshold: 0.08 }
  );
  reveals.forEach((el) => io.observe(el));
} else {
  reveals.forEach((el) => el.classList.add("visible"));
}

// Live GitHub Releases + OS detection
async function loadLatestRelease() {
  const primary = document.getElementById("primaryDownload");
  const navDownload = document.getElementById("navDownload");
  const notchVer = document.getElementById("notchVer");
  const releaseMeta = document.getElementById("releaseMeta");
  const dlWin = document.getElementById("dlWin");
  const dlLinux = document.getElementById("dlLinux");
  const dlAndroid = document.getElementById("dlAndroid");

  const ua = navigator.userAgent.toLowerCase();
  const osKey = ua.includes("android") ? "android" : ua.includes("linux") ? "linux" : "win";
  if (primary) {
    primary.textContent = osKey === "android" ? "Download for Android" : osKey === "linux" ? "Download for Linux" : "Download for Windows";
  }

  try {
    const res = await fetch("https://api.github.com/repos/solomarch/sm-craft/releases/latest");
    if (!res.ok) return;
    const rel = await res.json();
    const tag = rel.tag_name || "latest";
    if (notchVer) notchVer.textContent = tag;
    if (releaseMeta) releaseMeta.textContent = `${tag} · Free & Non-Commercial · Windows, Linux, Android`;

    const assets = Array.isArray(rel.assets) ? rel.assets : [];
    const win = assets.find((a) => /\.exe$/i.test(a.name));
    const linux = assets.find((a) => /appimage|linux/i.test(a.name));
    const apk = assets.find((a) => /\.apk$/i.test(a.name));

    if (win && dlWin) dlWin.href = win.browser_download_url;
    if (linux && dlLinux) dlLinux.href = linux.browser_download_url;
    if (apk && dlAndroid) dlAndroid.href = apk.browser_download_url;

    const chosen = osKey === "android" ? apk : osKey === "linux" ? linux : win;
    if (chosen && primary) primary.href = chosen.browser_download_url;
    if (chosen && navDownload) navDownload.href = chosen.browser_download_url;
  } catch {}
}

loadLatestRelease();
