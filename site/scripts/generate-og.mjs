import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';

const siteDir = resolve(import.meta.dirname, '..');
const cargoToml = readFileSync(resolve(siteDir, '../Cargo.toml'), 'utf8');
const versionMatch = cargoToml.match(/^version\s*=\s*"([^"]+)"/m);
if (!versionMatch) {
  throw new Error('Could not read package version from ../Cargo.toml');
}
const version = versionMatch[1];

const browserCandidates = [
  process.env.CHROME_PATH,
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/usr/bin/chromium-browser',
].filter(Boolean);

const browser = browserCandidates.find((p) => existsSync(p));
if (!browser) {
  throw new Error('No Chromium/Chrome/Edge binary found. Set CHROME_PATH and retry.');
}

const html = `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <link rel="preconnect" href="https://fonts.googleapis.com" />
    <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin />
    <link
      href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&family=JetBrains+Mono:wght@400;500&family=Space+Grotesk:wght@600;700&display=swap"
      rel="stylesheet"
    />
    <style>
      * { box-sizing: border-box; margin: 0; padding: 0; }
      body {
        width: 1200px; height: 630px; background: #0C0C0B; color: #F5F2EC;
        font-family: "Inter", system-ui, sans-serif;
        display: flex; flex-direction: column; justify-content: space-between;
        padding: 56px 68px; overflow: hidden;
      }
      .top { display: flex; align-items: center; justify-content: space-between; border-bottom: 1px solid rgba(245, 242, 236, 0.09); padding-bottom: 24px; }
      .brand { display: flex; align-items: center; gap: 14px; font-family: "Space Grotesk", sans-serif; font-size: 26px; font-weight: 600; letter-spacing: -0.02em; }
      .ver { font-family: "JetBrains Mono", monospace; font-size: 16px; color: #A69F95; background: #141311; border: 1px solid rgba(245, 242, 236, 0.14); padding: 6px 14px; border-radius: 999px; }
      .main { display: flex; align-items: center; justify-content: space-between; gap: 48px; }
      .copy { flex: 1; display: flex; flex-direction: column; gap: 20px; }
      h1 { font-family: "Space Grotesk", sans-serif; font-size: 62px; font-weight: 600; line-height: 1.04; letter-spacing: -0.03em; }
      p { font-size: 22px; line-height: 1.45; color: #A69F95; max-width: 620px; }
      .mono { font-family: "JetBrains Mono", monospace; color: #F5F2EC; }
      .instrument { width: 340px; height: 290px; background: #141311; border: 1px solid rgba(245, 242, 236, 0.12); border-radius: 16px; padding: 18px; display: flex; flex-direction: column; gap: 12px; }
      .inst-head { display: flex; justify-content: space-between; align-items: center; font-family: "JetBrains Mono", monospace; font-size: 13px; color: #A69F95; }
      .dot { width: 8px; height: 8px; border-radius: 999px; background: #52B788; display: inline-block; margin-right: 8px; }
      .well { flex: 1; background: #090908; border: 1px solid rgba(245, 242, 236, 0.08); border-radius: 10px; padding: 12px 24px 12px 14px; position: relative; display: flex; flex-direction: column; justify-content: space-between; font-family: "JetBrains Mono", monospace; font-size: 13px; color: #706A61; }
      .row { display: flex; justify-content: space-between; padding: 6px 0; border-bottom: 1px solid rgba(245,242,236,0.05); }
      .row:last-child { border-bottom: none; }
      .row.hi { color: #E87B35; }
      .thumb { position: absolute; right: 6px; top: 28px; width: 7px; height: 76px; border-radius: 999px; background: #E87B35; }
      .bottom { display: flex; align-items: center; justify-content: space-between; border-top: 1px solid rgba(245, 242, 236, 0.09); padding-top: 22px; font-family: "JetBrains Mono", monospace; font-size: 16px; }
      .cmds { display: flex; gap: 16px; }
      .cmd { background: #141311; border: 1px solid rgba(245, 242, 236, 0.12); border-radius: 10px; padding: 8px 16px; color: #F5F2EC; }
      .accent { color: #E87B35; margin-right: 8px; }
      .stats { color: #A69F95; font-size: 15px; }
    </style>
  </head>
  <body>
    <div class="top">
      <div class="brand">
        <svg width="28" height="28" viewBox="0 0 20 20" fill="none">
          <rect x="2" y="2" width="16" height="16" rx="4" stroke="rgba(245,242,236,0.28)" stroke-width="1.5" />
          <rect x="13" y="4.5" width="2.5" height="7" rx="1.25" fill="#E87B35" />
          <line x1="5.5" y1="7" x2="10" y2="7" stroke="rgba(245,242,236,0.6)" stroke-width="1.5" stroke-linecap="round" />
          <line x1="5.5" y1="10.5" x2="9" y2="10.5" stroke="rgba(245,242,236,0.35)" stroke-width="1.5" stroke-linecap="round" />
          <line x1="5.5" y1="14" x2="10" y2="14" stroke="rgba(245,242,236,0.2)" stroke-width="1.5" stroke-linecap="round" />
        </svg>
        <span>gpui-scroll</span>
      </div>
      <div class="ver">v${version} · Rust + WASM</div>
    </div>
    <div class="main">
      <div class="copy">
        <h1>Smooth 120fps scrolling for GPUI.</h1>
        <p>Overlay &amp; reserved scrollbars, <span class="mono">O(log n)</span> virtualization for 1M+ variable-height rows, and scroll-driven timelines.</p>
      </div>
      <div class="instrument">
        <div class="inst-head">
          <span><span class="dot"></span>Scrollbar Engine</span>
          <span style="color:#E87B35">~130 ns/frame</span>
        </div>
        <div class="well">
          <div class="row hi"><span>section::module_01</span><span>sticky</span></div>
          <div class="row"><span>row_0001 · f64</span><span>50.9 ns</span></div>
          <div class="row"><span>row_0002 · exp2</span><span>9.7 ns</span></div>
          <div class="row"><span>row_0003 · timeline</span><span>0.52 ns</span></div>
          <div class="row"><span>row_0004 · 1M rows</span><span>0 deps</span></div>
          <div class="thumb"></div>
        </div>
      </div>
    </div>
    <div class="bottom">
      <div class="cmds">
        <div class="cmd"><span class="accent">$</span>cargo add gpui-scroll</div>
        <div class="cmd"><span class="accent">$</span>npx skills add altobellidardo/gpui-scroll</div>
      </div>
      <div class="stats">#![forbid(unsafe_code)]</div>
    </div>
  </body>
</html>`;

const workDir = mkdtempSync(join(tmpdir(), 'gpui-scroll-og-'));
try {
  const htmlPath = join(workDir, 'og-card.html');
  const profileDir = join(workDir, 'profile');
  const outPath = resolve(siteDir, 'public/og-image.png');
  writeFileSync(htmlPath, html, 'utf8');

  execFileSync(
    browser,
    [
      '--headless=new',
      '--disable-gpu',
      `--user-data-dir=${profileDir}`,
      '--window-size=1200,630',
      '--hide-scrollbars',
      '--virtual-time-budget=3000',
      `--screenshot=${outPath}`,
      pathToFileURL(htmlPath).href,
    ],
    { stdio: 'inherit' },
  );
  console.log(`Generated ${outPath} for v${version}`);
} finally {
  rmSync(workDir, { recursive: true, force: true });
}
