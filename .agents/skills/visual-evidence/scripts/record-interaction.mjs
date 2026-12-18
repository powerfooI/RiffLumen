// Run from a disposable capture directory with Playwright, xterm and node-pty.
import { execFileSync } from "node:child_process";
import { mkdtemp, realpath, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { join, resolve, sep } from "node:path";
import { setTimeout as pause } from "node:timers/promises";
import { pathToFileURL } from "node:url";

const args = process.argv.slice(2);
const video = args.at(-1) === "--video";
if (video) args.pop();
if (!args[0] || args.length > 2 || (video && !args[1])) {
  throw new Error("Usage: record-interaction.mjs CHECKOUT [SCENARIO.mjs] [--video]");
}
const [checkout, scenarioPath] = args;
const cwd = await realpath(checkout);
if (process.cwd() === cwd || process.cwd().startsWith(cwd + sep)) {
  throw new Error("Run this helper from a scratch directory outside the checkout.");
}
const require = createRequire(resolve("package.json"));
const { chromium } = require("playwright");
const pty = require("node-pty");
const scenario = scenarioPath ? await import(pathToFileURL(resolve(scenarioPath))) : {};
const { cols = 110, rows = 34, flags = [] } = scenario;
const deviceScaleFactor = video ? 1 : (scenario.scale ?? 1);
if (video && typeof scenario.run !== "function") {
  throw new Error("Video needs a scenario with an exported run function.");
}
const outputDir = await mkdtemp(resolve("run-"));
console.error("Capture directory:", outputDir);
const run = (cmd, ...args) => execFileSync(cmd, args, {
  cwd, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"],
});
const build = run("cargo", "build", "--release", "--locked", "--bin", "rifflumen",
  "--message-format=json-render-diagnostics");
const binary = build.trim().split("\n").map(line => JSON.parse(line))
  .find(item => item.target?.name === "rifflumen" && item.executable)?.executable;
if (!binary) throw new Error("Cargo did not report a RiffLumen executable.");

const browser = await chromium.launch();
let session;
try {
  const metadata = {
    commit: run("git", "rev-parse", "HEAD").trim(),
    worktree: run("git", "status", "--short"),
    scenario: scenarioPath, cols, rows, flags, deviceScaleFactor, chromium: browser.version(),
  };
  await writeFile(join(outputDir, "capture.json"), JSON.stringify(metadata, null, 2));
  // Measure the actual cell grid before selecting the video dimensions.
  async function terminal(page) {
    await page.setContent('<body style="margin:0;background:#0f1217"><div id="screen"></div></body>');
    await page.addStyleTag({ path: require.resolve("@xterm/xterm/css/xterm.css") });
    await page.addScriptTag({ path: require.resolve("@xterm/xterm") });
    return page.evaluate(async options => {
      const term = window.term = new Terminal({
        ...options, fontFamily: "Menlo, monospace", fontSize: 16,
        scrollback: 0, theme: { background: "#0f1217" },
      });
      term.open(document.querySelector("#screen"));
      await document.fonts.ready;
      const { width, height } = document.querySelector(".xterm-screen").getBoundingClientRect();
      return { width: Math.ceil(width / 2) * 2, height: Math.ceil(height / 2) * 2 };
    }, { cols, rows });
  }
  const probe = await browser.newPage({ deviceScaleFactor });
  const viewport = await terminal(probe);
  await probe.close();
  const context = await browser.newContext({
    viewport, deviceScaleFactor,
    recordVideo: video ? { dir: outputDir, size: viewport } : undefined,
  });
  const page = await context.newPage();
  page.setDefaultTimeout(10000);
  await terminal(page);
  await page.exposeFunction("sendInput", data => session.write(data));
  await page.evaluate(() => {
    window.term.onData(data => window.sendInput(data));
    window.term.focus();
  });
  session = pty.spawn(binary, [...flags, "--home", join(outputDir, "library")], {
    cols, rows, cwd, name: "xterm-256color",
    env: { HOME: outputDir, LANG: "en_US.UTF-8", COLORTERM: "truecolor" },
  });
  const failed = new Promise((_, reject) => {
    session.onExit(({ exitCode, signal }) =>
      reject(new Error(`RiffLumen exited during capture (code ${exitCode}, signal ${signal})`)));
    session.onData(data => {
      page.evaluate(chunk => window.term.write(chunk), data).catch(reject);
    });
  });
  const waitFor = async text => {
    await page.waitForFunction(expected => {
      const buffer = window.term.buffer.active;
      for (let i = 0; i < buffer.length; i++) {
        if (buffer.getLine(i).translateToString().includes(expected)) return true;
      }
      return false;
    }, text);
    await page.evaluate(() => new Promise(done =>
      requestAnimationFrame(() => requestAnimationFrame(() => done()))));
  };
  async function capture() {
    const tools = { outputDir, waitFor };
    await waitFor("RIFFLUMEN");
    await scenario.setup?.(page, tools);
    if (video) await pause(1000);
    await scenario.run?.(page, tools);
    if (video) await pause(1000);
    await page.screenshot({ path: join(outputDir, "pr-shot.png") });
  }
  await Promise.race([capture(), failed]);
  const recording = page.video();
  await context.close();
  if (recording) {
    await recording.saveAs(join(outputDir, "raw.webm"));
    await recording.delete();
  }
  console.log(outputDir);
} finally {
  session?.kill();
  await browser.close();
}
