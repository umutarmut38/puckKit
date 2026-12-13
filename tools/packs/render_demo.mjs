#!/usr/bin/env node
/**
 * Renders `docs/demo.gif` from the real `puckkit` starter sprite atlases and manifests.
 *
 * Uses built-in Node APIs, headless Chrome (CDP), and `ffmpeg` (zero npm dependencies).
 * Run from anywhere in the repository:
 *   node tools/packs/render_demo.mjs
 */

import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(HERE, "..", "..");
const PACKS_DIR = path.join(REPO_ROOT, "crates", "puckkit", "assets", "packs");
const OUT_GIF = path.join(REPO_ROOT, "docs", "demo.gif");

const WIDTH = 880;
const HEIGHT = 500;
const FPS = 12;
const DURATION_SECS = 19.0;
const TOTAL_FRAMES = Math.round(DURATION_SECS * FPS);

const CHROME_CANDIDATES = [
  process.env.CHROME_BIN,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/Applications/Chromium.app/Contents/MacOS/Chromium",
  "google-chrome",
  "chromium",
].filter(Boolean);

function findChrome() {
  for (const candidate of CHROME_CANDIDATES) {
    if (candidate.startsWith("/") && fs.existsSync(candidate)) {
      return candidate;
    }
  }
  throw new Error("Chrome/Chromium binary not found; set CHROME_BIN to override");
}

function loadPackData(id) {
  const dir = path.join(PACKS_DIR, id);
  const manifest = JSON.parse(fs.readFileSync(path.join(dir, "pack.json"), "utf8"));
  const pngBase64 = fs.readFileSync(path.join(dir, "atlas.png")).toString("base64");
  return { manifest, dataUrl: `data:image/png;base64,${pngBase64}` };
}

function buildHtml(packs) {
  const packsJson = JSON.stringify(packs);
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: ${WIDTH}px;
    height: ${HEIGHT}px;
    overflow: hidden;
    font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", sans-serif;
    background: #0b1020;
    color: #eef2f8;
    -webkit-font-smoothing: antialiased;
    user-select: none;
  }

  .desktop {
    position: relative;
    width: ${WIDTH}px;
    height: ${HEIGHT}px;
    background:
      radial-gradient(ellipse 68% 60% at 78% 72%, rgba(45, 92, 168, 0.34), transparent 72%),
      radial-gradient(ellipse 56% 52% at 22% 82%, rgba(122, 62, 168, 0.24), transparent 70%),
      radial-gradient(ellipse 75% 48% at 50% 10%, rgba(28, 128, 160, 0.20), transparent 68%),
      linear-gradient(155deg, #0b101d 0%, #11182b 48%, #0e1422 100%);
    overflow: hidden;
  }

  /* Subtle ambient grid glow */
  .desktop::before {
    content: "";
    position: absolute;
    inset: 0;
    background-image:
      linear-gradient(rgba(255,255,255,0.022) 1px, transparent 1px),
      linear-gradient(90deg, rgba(255,255,255,0.022) 1px, transparent 1px);
    background-size: 32px 32px;
    mask-image: radial-gradient(circle at 60% 60%, rgba(0,0,0,0.6), transparent 85%);
    pointer-events: none;
  }

  /* macOS menu bar */
  .menubar {
    position: absolute;
    top: 0; left: 0; right: 0;
    height: 28px;
    padding: 0 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    background: rgba(18, 22, 34, 0.78);
    backdrop-filter: blur(18px);
    border-bottom: 1px solid rgba(255,255,255,0.08);
    font-size: 12.5px;
    font-weight: 500;
    color: rgba(240, 244, 252, 0.92);
    z-index: 20;
  }
  .menubar-left, .menubar-right {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .app-name { font-weight: 700; letter-spacing: -0.01em; }
  .menu-dim { color: rgba(230, 236, 248, 0.62); font-weight: 400; }
  .status-item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    border-radius: 5px;
    font-weight: 600;
    color: #f3f6fc;
  }
  .status-item.active {
    background: rgba(255, 255, 255, 0.16);
  }
  .status-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #5eead4;
    box-shadow: 0 0 8px rgba(94, 234, 212, 0.75);
  }

  /* Top-right stage pill */
  .stage-pill {
    position: absolute;
    top: 42px;
    right: 24px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-radius: 999px;
    background: rgba(19, 25, 39, 0.84);
    backdrop-filter: blur(16px);
    border: 1px solid rgba(148, 179, 232, 0.28);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.32);
    font-size: 12px;
    font-weight: 600;
    color: #e6eefb;
    letter-spacing: 0.005em;
    z-index: 15;
  }
  .stage-num {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: #2f7df6;
    color: #fff;
    font-size: 11px;
    font-weight: 700;
  }

  /* Terminal window */
  .terminal {
    position: absolute;
    left: 28px;
    top: 48px;
    width: 520px;
    height: 296px;
    border-radius: 11px;
    background: rgba(14, 18, 28, 0.90);
    backdrop-filter: blur(18px);
    border: 1px solid rgba(255, 255, 255, 0.12);
    box-shadow:
      0 22px 54px rgba(0, 0, 0, 0.55),
      0 0 0 0.5px rgba(255, 255, 255, 0.06) inset;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    z-index: 5;
  }
  .term-titlebar {
    height: 30px;
    padding: 0 12px;
    display: flex;
    align-items: center;
    background: rgba(28, 33, 46, 0.85);
    border-bottom: 1px solid rgba(255, 255, 255, 0.07);
    position: relative;
  }
  .traffic { display: flex; gap: 7px; }
  .dot { width: 11px; height: 11px; border-radius: 50%; }
  .dot.r { background: #ff5f57; }
  .dot.y { background: #febc2e; }
  .dot.g { background: #28c840; }
  .term-title {
    position: absolute;
    left: 50%;
    transform: translateX(-50%);
    font-size: 12px;
    font-weight: 600;
    color: rgba(226, 232, 244, 0.72);
  }
  .term-body {
    flex: 1;
    padding: 13px 15px;
    font-family: "SF Mono", Menlo, Monaco, ui-monospace, monospace;
    font-size: 11.7px;
    line-height: 1.62;
    color: #dbe6f6;
    overflow: hidden;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .line { margin-bottom: 4px; }
  .prompt { color: #5eead4; font-weight: 600; }
  .cmd { color: #f3f7ff; }
  .arg-flag { color: #93c5fd; }
  .arg-str { color: #fde68a; }
  .out { color: rgba(188, 204, 228, 0.62); }
  .out-ok { color: #4ade80; }
  .caret {
    display: inline-block;
    width: 7px;
    height: 13px;
    background: #93c5fd;
    vertical-align: -2px;
    margin-left: 1px;
  }

  /* Corner snap guide (subtle dashed frame during drag near corner) */
  .snap-guide {
    position: absolute;
    left: 24px;
    top: 380px;
    width: 96px;
    height: 96px;
    border-radius: 14px;
    border: 1.5px dashed rgba(96, 165, 250, 0.55);
    background: rgba(59, 130, 246, 0.08);
    opacity: 0;
    z-index: 6;
  }

  /* Pet floating panel */
  .pet-panel {
    position: absolute;
    width: 96px;
    height: 96px;
    z-index: 25;
  }
  .pet-panel.dragging {
    filter: drop-shadow(0 14px 18px rgba(0, 0, 0, 0.55));
  }
  #pet-canvas {
    width: 96px;
    height: 96px;
    image-rendering: pixelated;
    display: block;
    transform-origin: center center;
  }

  /* HUD speech bubble matching bubble_panel.rs */
  .bubble {
    position: absolute;
    min-width: 184px;
    max-width: 266px;
    padding: 10px 12px;
    border-radius: 11px;
    background: rgba(24, 29, 42, 0.84);
    backdrop-filter: blur(22px) saturate(160%);
    border: 1px solid rgba(140, 184, 245, 0.45);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.48);
    z-index: 24;
    opacity: 0;
    transform: translateY(6px) scale(0.98);
  }
  .bubble.visible {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
  .bubble.tone-info { border-color: rgba(140, 184, 245, 0.48); }
  .bubble.tone-ok   { border-color: rgba(71, 217, 122, 0.68); }
  .bubble.tone-warn { border-color: rgba(245, 184, 56, 0.72); }
  .bubble.tone-error { border-color: rgba(242, 87, 87, 0.78); }
  .bubble-title {
    font-size: 12.5px;
    font-weight: 700;
    color: #f4f7fc;
    line-height: 1.3;
  }
  .bubble-detail {
    margin-top: 3px;
    font-size: 11.5px;
    color: rgba(214, 224, 240, 0.76);
    line-height: 1.32;
  }
  .bubble-hint {
    margin-top: 6px;
    font-size: 10.5px;
    color: rgba(176, 192, 218, 0.56);
    line-height: 1.2;
  }

  /* Native-style macOS context menu */
  .ctx-menu, .ctx-submenu {
    position: absolute;
    padding: 5px;
    border-radius: 9px;
    background: rgba(34, 38, 50, 0.90);
    backdrop-filter: blur(26px) saturate(180%);
    border: 1px solid rgba(255, 255, 255, 0.16);
    box-shadow: 0 18px 44px rgba(0, 0, 0, 0.58);
    font-size: 12.5px;
    color: #eef2fa;
    z-index: 40;
    display: none;
  }
  .ctx-menu { width: 194px; }
  .ctx-submenu { width: 138px; z-index: 41; }
  .ctx-menu.open, .ctx-submenu.open { display: block; }
  .menu-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 10px 4px 22px;
    border-radius: 5px;
    line-height: 1.35;
    position: relative;
    white-space: nowrap;
  }
  .menu-item.disabled {
    padding-left: 10px;
    font-size: 11.5px;
    color: rgba(214, 222, 236, 0.52);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .menu-item.selected {
    background: #2b72e8;
    color: #ffffff;
  }
  .menu-item .check {
    position: absolute;
    left: 7px;
    font-size: 11px;
    font-weight: 700;
  }
  .menu-item .chev {
    font-size: 10px;
    opacity: 0.72;
  }
  .menu-sep {
    height: 1px;
    margin: 4px 8px;
    background: rgba(255, 255, 255, 0.11);
  }

  /* Click ripple & macOS pointer cursor */
  .click-ring {
    position: absolute;
    width: 34px;
    height: 34px;
    margin-left: -17px;
    margin-top: -17px;
    border-radius: 50%;
    border: 2px solid #7dd3fc;
    box-shadow: 0 0 12px rgba(125, 211, 252, 0.55);
    pointer-events: none;
    z-index: 55;
    opacity: 0;
  }
  .click-ring.right {
    border-color: #c084fc;
    box-shadow: 0 0 12px rgba(192, 132, 252, 0.60);
  }
  .cursor-tag {
    position: absolute;
    padding: 2px 7px;
    border-radius: 5px;
    background: rgba(15, 20, 32, 0.90);
    border: 1px solid rgba(255, 255, 255, 0.18);
    font-size: 10.5px;
    font-weight: 600;
    color: #e2ecf9;
    pointer-events: none;
    z-index: 58;
    opacity: 0;
    white-space: nowrap;
  }
  .cursor {
    position: absolute;
    width: 22px;
    height: 22px;
    pointer-events: none;
    z-index: 60;
    opacity: 0;
    filter: drop-shadow(0 2px 4px rgba(0, 0, 0, 0.65));
  }
</style>
</head>
<body>
<div class="desktop">
  <div class="menubar">
    <div class="menubar-left">
      <span class="app-name">Terminal</span>
      <span class="menu-dim">Shell</span>
      <span class="menu-dim">Edit</span>
      <span class="menu-dim">View</span>
      <span class="menu-dim">Window</span>
    </div>
    <div class="menubar-right">
      <span class="status-item" id="status-item"><span class="status-dot"></span>puck</span>
      <span class="menu-dim">Sun 12:42</span>
    </div>
  </div>

  <div class="stage-pill" id="stage-pill">
    <span class="stage-num" id="stage-num">1</span>
    <span id="stage-text">Send a continuous state</span>
  </div>

  <div class="terminal">
    <div class="term-titlebar">
      <div class="traffic">
        <span class="dot r"></span>
        <span class="dot y"></span>
        <span class="dot g"></span>
      </div>
      <div class="term-title">zsh — puck</div>
    </div>
    <div class="term-body" id="term-body"></div>
  </div>

  <div class="snap-guide" id="snap-guide"></div>

  <div class="bubble tone-info" id="bubble">
    <div class="bubble-title" id="bubble-title"></div>
    <div class="bubble-detail" id="bubble-detail"></div>
    <div class="bubble-hint" id="bubble-hint"></div>
  </div>

  <div class="pet-panel" id="pet-panel">
    <canvas id="pet-canvas" width="64" height="64"></canvas>
  </div>

  <div class="ctx-menu" id="ctx-menu" style="left: 598px; top: 196px;">
    <div class="menu-item disabled">All checks green!</div>
    <div class="menu-sep"></div>
    <div class="menu-item" id="mi-pet"><span>Pet</span><span class="chev">▶</span></div>
    <div class="menu-item"><span>Size</span><span class="chev">▶</span></div>
    <div class="menu-item"><span>Snap to Corner</span><span class="chev">▶</span></div>
    <div class="menu-item"><span>Hide Pet</span></div>
    <div class="menu-sep"></div>
    <div class="menu-item"><span>Quit</span></div>
  </div>

  <div class="ctx-submenu" id="ctx-submenu" style="left: 456px; top: 224px;">
    <div class="menu-item"><span>ARIADNE</span></div>
    <div class="menu-item" id="mi-axo"><span>AXO-LAB</span></div>
    <div class="menu-item"><span>BASTET-V2</span></div>
    <div class="menu-item"><span class="check">✓</span><span>CATHODE</span></div>
    <div class="menu-item"><span>CORVUS-X</span></div>
    <div class="menu-item"><span>KITSUNE-9</span></div>
    <div class="menu-item"><span>MINO-09</span></div>
    <div class="menu-item"><span>ONIBOT</span></div>
  </div>

  <div class="click-ring" id="click-ring"></div>
  <div class="cursor-tag" id="cursor-tag"></div>
  <svg class="cursor" id="cursor" viewBox="0 0 24 24">
    <path d="M4 2.5 L4 19.5 L8.6 15.2 L12.2 21.6 L14.8 20.2 L11.2 13.9 L17.3 13.9 Z"
          fill="#ffffff" stroke="#111520" stroke-width="1.6" stroke-linejoin="round" />
  </svg>
</div>

<script>
const PACKS = ${packsJson};
const IMAGES = {};
const FPS = ${FPS};

const canvas = document.getElementById("pet-canvas");
const ctx = canvas.getContext("2d");
ctx.imageSmoothingEnabled = false;

const petPanel = document.getElementById("pet-panel");
const bubbleEl = document.getElementById("bubble");
const bubbleTitle = document.getElementById("bubble-title");
const bubbleDetail = document.getElementById("bubble-detail");
const bubbleHint = document.getElementById("bubble-hint");
const termBody = document.getElementById("term-body");
const stageNum = document.getElementById("stage-num");
const stageText = document.getElementById("stage-text");
const ctxMenu = document.getElementById("ctx-menu");
const ctxSubmenu = document.getElementById("ctx-submenu");
const miPet = document.getElementById("mi-pet");
const miAxo = document.getElementById("mi-axo");
const cursorEl = document.getElementById("cursor");
const clickRing = document.getElementById("click-ring");
const cursorTag = document.getElementById("cursor-tag");
const snapGuide = document.getElementById("snap-guide");

window.__ready = Promise.all(
  Object.entries(PACKS).map(([id, pack]) => new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => { IMAGES[id] = img; resolve(); };
    img.onerror = reject;
    img.src = pack.dataUrl;
  }))
);

function easeInOut(u) {
  u = Math.max(0, Math.min(1, u));
  return u < 0.5 ? 2 * u * u : 1 - Math.pow(-2 * u + 2, 2) / 2;
}

function easeOutCubic(u) {
  u = Math.max(0, Math.min(1, u));
  return 1 - Math.pow(1 - u, 3);
}

function lerp(a, b, u) {
  return a + (b - a) * u;
}

function drawPackFrame(packId, clipName, clipFrameIdx, mirror) {
  const pack = PACKS[packId].manifest;
  const img = IMAGES[packId];
  const clip = pack.clips[clipName] || pack.clips[pack.default_clip];
  const localIdx = clip.looping
    ? (clipFrameIdx % clip.count)
    : Math.min(clipFrameIdx, clip.count - 1);
  const tileIdx = clip.start + localIdx;
  const col = tileIdx % pack.cols;
  const row = Math.floor(tileIdx / pack.cols);
  const ts = pack.tile_size;
  ctx.clearRect(0, 0, 64, 64);
  ctx.drawImage(img, col * ts, row * ts, ts, ts, 0, 0, 64, 64);
  canvas.style.transform = mirror ? "scaleX(-1)" : "scaleX(1)";
}

function escapeHtml(s) {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function colorizeCmd(text) {
  // Light syntax tinting for flags and quoted strings.
  const parts = [];
  let i = 0;
  while (i < text.length) {
    if (text[i] === '"') {
      let j = i + 1;
      while (j < text.length && text[j] !== '"') j++;
      const end = j < text.length ? j + 1 : j;
      parts.push('<span class="arg-str">' + escapeHtml(text.slice(i, end)) + '</span>');
      i = end;
    } else if (text[i] === '-' && (i === 0 || text[i - 1] === ' ')) {
      let j = i;
      while (j < text.length && text[j] !== ' ') j++;
      parts.push('<span class="arg-flag">' + escapeHtml(text.slice(i, j)) + '</span>');
      i = j;
    } else {
      let j = i + 1;
      while (j < text.length && text[j] !== '"' && !(text[j] === '-' && text[j - 1] === ' ')) j++;
      parts.push('<span class="cmd">' + escapeHtml(text.slice(i, j)) + '</span>');
      i = j;
    }
  }
  return parts.join("");
}

function renderTerminal(t) {
  const cmd1 = 'puck state working "Running tests" --detail "14/20 passing"';
  const cmd2 = 'puck event celebrate "All checks green!" --tone ok --sticky';
  const lines = [];
  lines.push('<div class="line"><span class="out"># puck serve is running in the menu bar (● puck)</span></div>');

  // Command 1 types from t=0.25s to t=1.55s, runs at t=1.7s
  if (t < 1.7) {
    const typed = Math.floor(Math.max(0, Math.min(1, (t - 0.25) / 1.3)) * cmd1.length);
    lines.push('<div class="line"><span class="prompt">$ </span>' + colorizeCmd(cmd1.slice(0, typed)) + '<span class="caret"></span></div>');
  } else {
    lines.push('<div class="line"><span class="prompt">$ </span>' + colorizeCmd(cmd1) + '</div>');
  }

  // Command 2 types from t=4.0s to t=5.45s, runs at t=5.6s
  if (t >= 3.9 && t < 5.6) {
    const typed = Math.floor(Math.max(0, Math.min(1, (t - 4.0) / 1.45)) * cmd2.length);
    lines.push('<div class="line"><span class="prompt">$ </span>' + colorizeCmd(cmd2.slice(0, typed)) + '<span class="caret"></span></div>');
  } else if (t >= 5.6) {
    lines.push('<div class="line"><span class="prompt">$ </span>' + colorizeCmd(cmd2) + '</div>');
  }

  // Idle prompt after commands
  if (t >= 5.6) {
    let note = "";
    if (t >= 8.9 && t < 11.4) {
      note = '<div class="line"><span class="out-ok"># clicked pet → plays petted clip + reveals bubble</span></div>';
    } else if (t >= 11.4 && t < 15.2) {
      note = '<div class="line"><span class="out-ok"># right-click → Pet ▸ AXO-LAB swaps pack live</span></div>';
    } else if (t >= 15.2) {
      note = '<div class="line"><span class="out-ok"># drag across screen → flips inward + snaps to corner</span></div>';
    }
    if (note) lines.push(note);
    lines.push('<div class="line"><span class="prompt">$ </span><span class="caret"></span></div>');
  }

  termBody.innerHTML = lines.join("");
}

function showBubble(opts) {
  if (!opts) {
    bubbleEl.classList.remove("visible");
    return;
  }
  bubbleEl.className = "bubble visible tone-" + (opts.tone || "info");
  bubbleTitle.textContent = opts.title;
  bubbleDetail.textContent = opts.detail || "";
  bubbleDetail.style.display = opts.detail ? "block" : "none";
  bubbleHint.textContent = opts.hint || "";
  bubbleHint.style.display = opts.hint ? "block" : "none";

  // Place inward above pet (matches layout::bubble_origin)
  const petX = opts.petX;
  const petY = opts.petY;
  const petSize = 96;
  const onRight = (petX + petSize / 2) >= (${WIDTH} / 2);
  bubbleEl.style.bottom = (${HEIGHT} - petY + 10) + "px";
  bubbleEl.style.top = "auto";
  if (onRight) {
    bubbleEl.style.right = (${WIDTH} - (petX + petSize)) + "px";
    bubbleEl.style.left = "auto";
  } else {
    bubbleEl.style.left = petX + "px";
    bubbleEl.style.right = "auto";
  }
}

function showRipple(x, y, progress, isRight) {
  if (progress < 0 || progress > 1) {
    clickRing.style.opacity = "0";
    return;
  }
  const scale = lerp(0.45, 1.45, easeOutCubic(progress));
  clickRing.className = isRight ? "click-ring right" : "click-ring";
  clickRing.style.left = x + "px";
  clickRing.style.top = y + "px";
  clickRing.style.transform = "scale(" + scale.toFixed(3) + ")";
  clickRing.style.opacity = (1 - progress).toFixed(3);
}

function showCursorTag(x, y, label) {
  if (!label) {
    cursorTag.style.opacity = "0";
    return;
  }
  cursorTag.textContent = label;
  cursorTag.style.top = (y - 10) + "px";
  if (x > 680) {
    cursorTag.style.left = "auto";
    cursorTag.style.right = (${WIDTH} - x + 14) + "px";
  } else {
    cursorTag.style.right = "auto";
    cursorTag.style.left = (x + 18) + "px";
  }
  cursorTag.style.opacity = "1";
}

window.__renderFrame = function(frameIdx) {
  const t = frameIdx / FPS;

  // Stage pill
  if (t < 3.9) {
    stageNum.textContent = "1";
    stageText.textContent = "Send a state from the CLI";
  } else if (t < 8.1) {
    stageNum.textContent = "2";
    stageText.textContent = "Trigger a sticky reaction event";
  } else if (t < 11.3) {
    stageNum.textContent = "3";
    stageText.textContent = "Click the pet to poke it";
  } else if (t < 15.2) {
    stageNum.textContent = "4";
    stageText.textContent = "Right-click menu → switch pack";
  } else {
    stageNum.textContent = "5";
    stageText.textContent = "Drag across screen → snap & flip";
  }

  renderTerminal(t);

  // Pet position, pack, clip, mirror
  let packId = t < 13.7 ? "cathode" : "axo-lab";
  let petX = 760;
  let petY = 380;
  let dragging = false;

  if (t >= 15.6 && t < 17.0) {
    dragging = true;
    const u = easeInOut((t - 15.6) / 1.4);
    petX = lerp(760, 56, u);
    petY = 380 - Math.sin(u * Math.PI) * 14 + u * 8;
  } else if (t >= 17.0 && t < 17.35) {
    const u = easeOutCubic((t - 17.0) / 0.35);
    petX = lerp(56, 24, u);
    petY = lerp(388, 380, u);
  } else if (t >= 17.35) {
    petX = 24;
    petY = 380;
  }

  // Inward flip matches layout::should_mirror(PackFacing::Right): mirrors on right half.
  const mirror = (petX + 48) >= (${WIDTH} / 2);

  // Determine clip & frame index using exact manifest timings
  let clip = "idle";
  let clipFrame = frameIdx;

  if (t < 1.7) {
    clip = "idle";
    clipFrame = frameIdx;
  } else if (t < 5.6) {
    clip = "working";
    clipFrame = Math.floor((t - 1.7) * FPS);
  } else if (t < 6.1) {
    // Real cathode transition bridge into_happy (6 frames = 0.5s)
    clip = "into_happy";
    clipFrame = Math.floor((t - 5.6) * FPS);
  } else if (t < 8.9) {
    clip = "celebrate";
    clipFrame = Math.floor((t - 6.1) * FPS);
  } else if (t < 9.9) {
    // Real petted one-shot (12 frames = 1.0s)
    clip = "petted";
    clipFrame = Math.floor((t - 8.9) * FPS);
  } else if (t < 13.7) {
    clip = "celebrate";
    clipFrame = Math.floor((t - 9.9) * FPS);
  } else if (t < 15.6) {
    clip = "happy";
    clipFrame = Math.floor((t - 13.7) * FPS);
  } else if (t < 17.35) {
    clip = "idle";
    clipFrame = Math.floor((t - 15.6) * FPS);
  } else {
    clip = "happy";
    clipFrame = Math.floor((t - 17.35) * FPS);
  }

  petPanel.style.left = Math.round(petX) + "px";
  petPanel.style.top = Math.round(petY) + "px";
  petPanel.className = dragging ? "pet-panel dragging" : "pet-panel";
  drawPackFrame(packId, clip, clipFrame, mirror);

  // Snap guide appears while dragging close to bottom-left corner
  snapGuide.style.opacity = (t >= 16.45 && t < 17.15) ? "1" : "0";

  // Context menu state (Beat 4: t=11.5s .. 13.7s)
  const menuOpen = t >= 11.55 && t < 13.7;
  const subOpen = t >= 12.2 && t < 13.7;
  ctxMenu.className = menuOpen ? "ctx-menu open" : "ctx-menu";
  ctxSubmenu.className = subOpen ? "ctx-submenu open" : "ctx-submenu";
  miPet.className = subOpen ? "menu-item selected" : "menu-item";
  miAxo.className = (t >= 12.85 && t < 13.7) ? "menu-item selected" : "menu-item";

  // Speech bubble state
  if (t >= 1.7 && t < 5.6) {
    showBubble({
      title: "Running tests",
      detail: "14/20 passing",
      hint: "Click to jump to Terminal →",
      tone: "info",
      petX, petY
    });
  } else if (t >= 5.6 && t < 11.55) {
    showBubble({
      title: "All checks green!",
      detail: "",
      hint: "Click to jump to Terminal →",
      tone: "ok",
      petX, petY
    });
  } else if (t >= 13.8 && t < 15.5) {
    showBubble({
      title: "Switched to AXO-LAB",
      detail: "Same live state, new pack",
      hint: "Click to jump to Terminal →",
      tone: "ok",
      petX, petY
    });
  } else if (t >= 17.35) {
    showBubble({
      title: "Snapped to Bottom-Left",
      detail: "Flipped inward automatically",
      hint: "Click to jump to Terminal →",
      tone: "info",
      petX, petY
    });
  } else {
    showBubble(null);
  }

  // Cursor path & click ripples
  let cx = -40, cy = -40, cVisible = false;
  let ripple = null;
  let tag = null;

  if (t >= 8.1 && t < 18.2) {
    cVisible = true;
    if (t < 8.8) {
      // Glide to pet center for left-click poke
      const u = easeInOut((t - 8.1) / 0.7);
      cx = lerp(580, 808, u);
      cy = lerp(290, 428, u);
    } else if (t < 11.4) {
      cx = 808; cy = 428;
      if (t >= 8.85 && t < 9.35) {
        ripple = { x: 808, y: 428, p: (t - 8.85) / 0.5, right: false };
      }
      if (t >= 8.85 && t < 10.2) tag = "Click (poke)";
    } else if (t < 12.15) {
      // Right-click pet at 11.5s, then move up to "Pet ▸" item (x=668, y=248)
      if (t < 11.75) {
        cx = 808; cy = 428;
        if (t >= 11.45) {
          ripple = { x: 808, y: 428, p: (t - 11.45) / 0.45, right: true };
          tag = "Right-click";
        }
      } else {
        const u = easeInOut((t - 11.75) / 0.4);
        cx = lerp(808, 668, u);
        cy = lerp(428, 248, u);
      }
    } else if (t < 13.0) {
      // Move into submenu onto AXO-LAB (x=520, y=264)
      const u = easeInOut((t - 12.3) / 0.55);
      cx = lerp(668, 520, u);
      cy = lerp(248, 264, u);
    } else if (t < 13.9) {
      cx = 520; cy = 264;
      if (t >= 13.55 && t < 13.9) {
        ripple = { x: 520, y: 264, p: (t - 13.55) / 0.35, right: false };
      }
    } else if (t < 15.6) {
      // Move back onto AXO-LAB to grab & drag
      const u = easeInOut((t - 14.9) / 0.65);
      cx = lerp(520, 808, u);
      cy = lerp(264, 428, u);
    } else if (t < 17.0) {
      // Dragging pet leftward
      cx = petX + 48;
      cy = petY + 48;
      tag = "Dragging…";
    } else {
      // Released near bottom-left corner
      cx = 104;
      cy = 436;
      if (t < 17.4) {
        ripple = { x: 104, y: 436, p: (t - 17.0) / 0.4, right: false };
      }
    }
  }

  cursorEl.style.opacity = cVisible ? "1" : "0";
  cursorEl.style.left = Math.round(cx) + "px";
  cursorEl.style.top = Math.round(cy) + "px";
  if (ripple) {
    showRipple(ripple.x, ripple.y, ripple.p, ripple.right);
  } else {
    showRipple(0, 0, -1, false);
  }
  showCursorTag(cx, cy, tag);
};
</script>
</body>
</html>`;
}

class CdpClient {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    ws.addEventListener("message", (event) => {
      const msg = JSON.parse(event.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message));
        else resolve(msg.result);
      }
    });
  }

  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  close() {
    this.ws.close();
  }
}

async function waitForDevToolsPort(userDataDir, timeoutMs = 15000) {
  const portFile = path.join(userDataDir, "DevToolsActivePort");
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (fs.existsSync(portFile)) {
      const text = fs.readFileSync(portFile, "utf8").trim();
      const [portStr] = text.split("\n");
      const port = Number(portStr);
      if (port > 0) return port;
    }
    await new Promise((r) => setTimeout(r, 50));
  }
  throw new Error("Timed out waiting for Chrome DevToolsActivePort");
}

function runCommand(cmd, args) {
  return new Promise((resolve, reject) => {
    const child = spawn(cmd, args, { stdio: ["ignore", "pipe", "pipe"] });
    let stderr = "";
    child.stderr.on("data", (d) => (stderr += d.toString()));
    child.on("error", reject);
    child.on("close", (code) => {
      if (code === 0) resolve();
      else reject(new Error(`${cmd} exited ${code}:\n${stderr}`));
    });
  });
}

async function main() {
  const chromeBin = findChrome();
  const packs = {
    cathode: loadPackData("cathode"),
    "axo-lab": loadPackData("axo-lab"),
  };
  const html = buildHtml(packs);

  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), "puck-demo-"));
  const framesDir = path.join(tmpRoot, "frames");
  const userDataDir = path.join(tmpRoot, "chrome-profile");
  fs.mkdirSync(framesDir);
  fs.mkdirSync(userDataDir);

  const server = http.createServer((req, res) => {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end(html);
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port: httpPort } = server.address();

  const chrome = spawn(
    chromeBin,
    [
      "--headless=new",
      "--remote-debugging-port=0",
      `--user-data-dir=${userDataDir}`,
      `--window-size=${WIDTH},${HEIGHT}`,
      "--force-device-scale-factor=1",
      "--hide-scrollbars",
      "--no-first-run",
      "--no-default-browser-check",
      "about:blank",
    ],
    { stdio: "ignore" }
  );

  try {
    const cdpPort = await waitForDevToolsPort(userDataDir);
    const targets = await fetch(`http://127.0.0.1:${cdpPort}/json/list`).then((r) => r.json());
    const pageTarget = targets.find((t) => t.type === "page") || targets[0];
    if (!pageTarget?.webSocketDebuggerUrl) {
      throw new Error("Could not locate Chrome page target WebSocket");
    }

    const ws = new WebSocket(pageTarget.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
      ws.addEventListener("open", resolve, { once: true });
      ws.addEventListener("error", reject, { once: true });
    });
    const cdp = new CdpClient(ws);

    await cdp.send("Page.enable");
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: WIDTH,
      height: HEIGHT,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await cdp.send("Page.navigate", { url: `http://127.0.0.1:${httpPort}/` });

    // Wait for sprite sheet data URLs to decode cleanly.
    await new Promise((r) => setTimeout(r, 250));
    await cdp.send("Runtime.evaluate", {
      expression: "window.__ready",
      awaitPromise: true,
    });

    for (let f = 0; f < TOTAL_FRAMES; f++) {
      await cdp.send("Runtime.evaluate", {
        expression: `window.__renderFrame(${f})`,
      });
      const { data } = await cdp.send("Page.captureScreenshot", { format: "png" });
      const file = path.join(framesDir, `frame_${String(f).padStart(4, "0")}.png`);
      fs.writeFileSync(file, Buffer.from(data, "base64"));
    }

    cdp.close();

    // Optionally dump 5 inspection keyframes when DUMP_KEYFRAMES_DIR is set.
    if (process.env.DUMP_KEYFRAMES_DIR) {
      fs.mkdirSync(process.env.DUMP_KEYFRAMES_DIR, { recursive: true });
      for (const kf of [30, 80, 110, 158, 199, 218]) {
        const src = path.join(framesDir, `frame_${String(kf).padStart(4, "0")}.png`);
        const dst = path.join(process.env.DUMP_KEYFRAMES_DIR, `kf_${kf}.png`);
        fs.copyFileSync(src, dst);
      }
    }

    const palette = path.join(tmpRoot, "palette.png");
    const inputPattern = path.join(framesDir, "frame_%04d.png");
    fs.mkdirSync(path.dirname(OUT_GIF), { recursive: true });

    await runCommand("ffmpeg", [
      "-y",
      "-framerate",
      String(FPS),
      "-i",
      inputPattern,
      "-vf",
      "palettegen=max_colors=256:stats_mode=diff",
      palette,
    ]);
    await runCommand("ffmpeg", [
      "-y",
      "-framerate",
      String(FPS),
      "-i",
      inputPattern,
      "-i",
      palette,
      "-lavfi",
      "paletteuse=dither=bayer:bayer_scale=3:diff_mode=rectangle",
      "-loop",
      "0",
      OUT_GIF,
    ]);

    const sizeKiB = (fs.statSync(OUT_GIF).size / 1024).toFixed(1);
    console.log(`wrote ${OUT_GIF} (${WIDTH}x${HEIGHT} @ ${FPS}fps, ${TOTAL_FRAMES} frames, ${sizeKiB} KiB)`);
  } finally {
    chrome.kill("SIGTERM");
    server.close();
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
