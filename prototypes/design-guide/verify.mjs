import assert from "node:assert/strict";
import fs from "node:fs/promises";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";
const here = path.dirname(fileURLToPath(import.meta.url));
const require = createRequire(
  path.resolve(here, "../../ui-tests/package.json"),
);
const { chromium } = require("playwright");
const output = path.join(here, "verification");
await fs.mkdir(output, { recursive: true });
const assets = {
  "/": "index.html",
  "/prototype.css": "prototype.css",
  "/prototype.js": "prototype.js",
};
const server = http.createServer(async (req, res) => {
  const file = assets[new URL(req.url, "http://localhost").pathname];
  if (!file) return res.writeHead(404).end();
  res.writeHead(200, {
    "Content-Type": file.endsWith("css")
      ? "text/css"
      : file.endsWith("js")
        ? "text/javascript"
        : "text/html",
  });
  res.end(await fs.readFile(path.join(here, file)));
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const browser = await chromium.launch({ channel: "msedge", headless: true });
const page = await browser.newPage({
  viewport: { width: 1280, height: 840 },
  acceptDownloads: true,
});
const errors = [],
  checks = [],
  contrast = [],
  audits = [];
const check = (value, label) => {
  assert.ok(value, label);
  checks.push(label);
};
page.on("pageerror", (e) => errors.push(e.message));
const base = `http://127.0.0.1:${server.address().port}`;
await page.route("**/*", (route) =>
  route.request().url().startsWith(base) ? route.continue() : route.abort(),
);
async function screenshot(name) {
  await page.screenshot({
    path: path.join(output, name + ".png"),
    fullPage: true,
  });
}
async function audit(label) {
  if (!(await page.evaluate(() => !!window.axe)))
    await page.addScriptTag({ path: require.resolve("axe-core/axe.min.js") });
  const result = await page.evaluate(() =>
    window.axe.run(document, {
      runOnly: {
        type: "tag",
        values: ["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"],
      },
    }),
  );
  audits.push({
    label,
    violations: result.violations.map((v) => ({
      id: v.id,
      nodes: v.nodes.map((n) => n.target),
    })),
    incomplete: result.incomplete.map((v) => ({
      id: v.id,
      nodes: v.nodes.map((n) => ({
        target: n.target,
        summary: n.failureSummary,
      })),
    })),
  });
  check(
    result.violations.length === 0,
    `axe: ${label}: ${JSON.stringify(audits.at(-1).violations)}`,
  );
}
async function contrastCheck(theme) {
  const results = await page.evaluate(() => {
    const style = getComputedStyle(document.documentElement);
    const value = (name) => style.getPropertyValue(name).trim();
    const luminance = (hex) => {
      let digits = hex.replace("#", "");
      if (digits.length === 3)
        digits = digits
          .split("")
          .map((c) => c + c)
          .join("");
      const rgb = digits
        .match(/../g)
        .map((c) => parseInt(c, 16) / 255)
        .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
      return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    };
    const ratio = (a, b) => {
      const [x, y] = [luminance(a), luminance(b)].sort((a, b) => b - a);
      return (x + 0.05) / (y + 0.05);
    };
    const pairs = [];
    for (const bg of ["--bg", "--surface", "--raised"]) {
      for (const fg of [
        "--text",
        "--muted",
        "--accent",
        "--success",
        "--danger",
        "--warning",
      ]) {
        pairs.push({
          fg,
          bg,
          minimum: 4.5,
          ratio: ratio(value(fg), value(bg)),
        });
      }
      pairs.push({
        fg: "--control-border",
        bg,
        minimum: 3,
        ratio: ratio(value("--control-border"), value(bg)),
      });
    }
    pairs.push({
      fg: "--accent-text",
      bg: "--accent",
      minimum: 4.5,
      ratio: ratio(value("--accent-text"), value("--accent")),
    });
    for (const colour of ["success", "danger", "warning"])
      pairs.push({
        fg: `--${colour}`,
        bg: `--${colour}-bg`,
        minimum: 4.5,
        ratio: ratio(value(`--${colour}`), value(`--${colour}-bg`)),
      });
    return pairs;
  });
  contrast.push({ theme, pairs: results });
  check(
    results.every((p) => p.ratio >= p.minimum),
    `Contrast: ${theme}: ${JSON.stringify(results.filter((p) => p.ratio < p.minimum))}`,
  );
}
try {
  await page.goto(base);
  await page.getByRole("heading", { name: "Accounts", exact: true }).waitFor();
  check(
    (await page.locator("tbody tr").count()) === 18,
    "Realistic labelled sample dataset renders",
  );
  check(
    await page
      .getByText("Prototype / sample data", { exact: true })
      .isVisible(),
    "Sample data is clearly labelled",
  );
  await page.keyboard.press("Tab");
  check(
    await page
      .locator(".skip-link")
      .evaluate((el) => el === document.activeElement),
    "Keyboard reaches skip link first",
  );
  await page.keyboard.press("Enter");
  check(
    await page.locator("main").evaluate((el) => el === document.activeElement),
    "Skip link moves focus into content",
  );
  await page.locator("#launch-button").click();
  check(
    (await page.locator("#launch-errors").isVisible()) &&
      (await page
        .locator("#launch-errors")
        .evaluate((el) => el === document.activeElement)),
    "Invalid launch focuses a persistent error summary",
  );
  const kestrel = page.getByRole("checkbox", {
    name: "Select Kestrel",
    exact: true,
  });
  await kestrel.focus();
  await page.keyboard.press("Space");
  check(
    (await kestrel.isChecked()) &&
      (await kestrel.evaluate((el) => el === document.activeElement)),
    "Keyboard selection preserves checkbox focus",
  );
  await page
    .getByRole("checkbox", { name: "Select Sora", exact: true })
    .check();
  check(
    (await page.locator("#selection-summary").innerText()) ===
      "2 accounts selected",
    "Launch summary follows selection",
  );
  await page.locator("#experience").selectOption("custom");
  await page.locator("#place-id").fill("abc");
  await page.locator("#launch-button").click();
  check(
    (await page.locator("#place-id").getAttribute("aria-invalid")) === "true" &&
      (await page.locator("#place-id").inputValue()) === "abc",
    "Place validation preserves input and associates its error",
  );
  await page.locator("#place-id").fill("189707");
  check(
    (await page.locator("#place-id").getAttribute("aria-invalid")) === "false",
    "Correcting the place clears its error",
  );
  await page.locator("#launch-options summary").click();
  await page.locator("#launch-mode").selectOption("private");
  await page.locator("#launch-button").click();
  check(
    await page.locator("#server-error").isVisible(),
    "Private launches require a server code",
  );
  await page.locator("#launch-mode").selectOption("game");
  await page.locator("#launch-button").click();
  await page.waitForFunction(() =>
    document
      .querySelector("#feedback")
      .textContent.startsWith("Simulated launch finished"),
  );
  check(
    await page.locator("#cancel-launch").isHidden(),
    "Demo queue completes without a real launch",
  );
  await page.locator("#launch-button").click();
  await page.locator("#cancel-launch").click();
  check(
    (await page.locator(".session.launching").count()) === 0,
    "Cancelling a queue clears incomplete demo launches",
  );
  await page.locator("#account-search").fill("no such account");
  check(
    await page
      .getByRole("heading", { name: "No matching accounts" })
      .isVisible(),
    "No-results state offers recovery",
  );
  await page.locator("#empty-action").click();
  check(
    (await page.locator("tbody tr").count()) === 18,
    "Clearing filters restores results",
  );
  await page.locator("#account-search").fill("renée");
  check(
    (await page.locator("tbody tr").count()) === 1 &&
      new URL(page.url()).searchParams.get("q") === "renée",
    "Search handles accented names and updates URL state",
  );
  await page.locator("#account-search").fill("");
  await page.locator("#add-account").click();
  await page.locator("#dialog-submit").click();
  check(
    (await page.locator("#new-name").getAttribute("aria-invalid")) === "true",
    "Add account exposes an associated error",
  );
  await audit("add validation dialog");
  await page.locator("#new-name").fill("Tamsin / prototype");
  await page.locator("#new-username").fill("tamsin_preview");
  await page.locator("#dialog-submit").click();
  await page.locator("#dialog").waitFor({ state: "hidden" });
  check(
    (await page.locator("tbody tr").count()) === 19,
    "Add sample account works",
  );
  check(
    await page
      .locator("#add-account")
      .evaluate((el) => el === document.activeElement),
    "Dialog returns focus to its trigger",
  );
  await page.locator('[data-action="move"]').click();
  await page.locator("#move-group").selectOption("");
  await page.locator("#dialog-submit").click();
  await page.locator('[data-action="remove"]').click();
  await page.locator("#dialog-submit").click();
  await page.locator("#dialog").waitFor({ state: "hidden" });
  check(
    (await page.locator("#undo").isVisible()) &&
      (await page.locator("tbody tr").count()) === 17,
    "Removal clearly offers undo",
  );
  await page.locator("#undo").click();
  check(
    (await page.locator("tbody tr").count()) === 19,
    "Undo restores the sample accounts",
  );
  await page.locator("#new-group").click();
  await page.locator("#new-group-name").fill("After hours");
  await page.locator("#dialog-submit").click();
  check(
    await page
      .getByRole("button", { name: "After hours 0", exact: true })
      .isVisible(),
    "Empty custom groups appear",
  );
  await page.locator(".utility-menu summary").click();
  await page.locator('[data-action="import"]').click();
  await page.locator("#dialog-submit").click();
  check(
    (await page.locator("tbody tr").count()) === 22,
    "Sample import adds only its example accounts",
  );
  await page.locator(".utility-menu summary").click();
  const downloadPromise = page.waitForEvent("download");
  await page.locator('[data-action="export"]').click();
  check(
    (await downloadPromise).suggestedFilename() ===
      "orbit-sample-accounts.json",
    "Sample export is explicitly named",
  );
  await page.locator('[data-view="places"]').click();
  await page.locator('[data-place="workshop"]').click();
  check(
    (await page.locator("#experience").inputValue()) === "workshop",
    "Places choose the launch destination",
  );
  await page.locator('[data-view="activity"]').click();
  check(
    (await page.locator(".activity-list li").count()) > 0,
    "Activity reports simulated actions",
  );
  await page.locator('[data-view="settings"]').click();
  await page.goBack();
  check(
    await page
      .getByRole("heading", { name: "Activity", exact: true })
      .isVisible(),
    "Browser Back restores the previous destination",
  );
  await page.locator('[data-view="settings"]').click();
  const fills = [];
  for (const theme of ["blue", "violet", "light"]) {
    await page.locator("#theme").selectOption(theme);
    await contrastCheck(theme);
    await page.locator('[data-view="accounts"]').click();
    fills.push(
      await page.locator("#launch-button").evaluate((el) => {
        const s = getComputedStyle(el);
        return {
          colour: s.backgroundColor,
          image: s.backgroundImage,
          shadow: s.boxShadow,
        };
      }),
    );
    await audit(theme + " account view");
    await page.locator('[data-view="settings"]').click();
  }
  check(
    fills[0].colour !== fills[1].colour &&
      fills.every((f) => f.image === "none" && f.shadow === "none"),
    "Launch remains solid and follows both dark accents",
  );
  await page.locator("#theme").selectOption("blue");
  await page.locator('[data-view="accounts"]').click();
  await page.locator("#launch-options summary").click();
  await page.locator("#scenario").selectOption("mixed");
  await page.locator("#experience").selectOption("189707");
  await screenshot("desktop");
  await page
    .getByRole("checkbox", { name: "Select Kestrel", exact: true })
    .check();
  await page
    .getByRole("checkbox", { name: "Select Night bus", exact: true })
    .check();
  await screenshot("selected");
  await page
    .getByRole("checkbox", { name: "Select Kestrel", exact: true })
    .uncheck();
  await page
    .getByRole("checkbox", { name: "Select Night bus", exact: true })
    .uncheck();
  for (const count of [0, 1, 2, 50, 5000]) {
    await page.evaluate((count) => {
      accounts = makeAccounts(count);
      groups = new Set(accounts.map((a) => a.group).filter(Boolean));
      selected.clear();
      pageNumber = 1;
      query = "";
      groupFilter = "all";
      renderView();
    }, count);
    check(
      (await page.locator("tbody tr").count()) === Math.min(count, 25),
      `Dataset ${count}: pagination remains bounded`,
    );
  }
  await page.locator("#next-page").click();
  check(
    (await page.locator("#page-count").innerText()) === "Page 2 of 200",
    "Large sample sets support returning to a page",
  );
  await screenshot("large");
  await page.locator("#scenario").selectOption("expired");
  await screenshot("expired");
  await page.locator("#scenario").selectOption("empty");
  check(
    await page.getByRole("heading", { name: "No accounts yet" }).isVisible(),
    "Empty dataset explains the next action",
  );
  await screenshot("empty");
  await page.locator("#scenario").selectOption("loading");
  check(
    await page.locator("#loading-message").isVisible(),
    "Loading preview is explicitly held for inspection",
  );
  await screenshot("loading");
  await page.locator("#scenario").selectOption("offline");
  check(
    await page.locator("#offline-message").isVisible(),
    "Offline state keeps account data visible",
  );
  await page.locator("#scenario").selectOption("mixed");
  await page.setViewportSize({ width: 320, height: 800 });
  check(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
    "320px reflow has no page-wide horizontal scrolling",
  );
  await audit("320px layout");
  await screenshot("mobile");
  await page.setViewportSize({ width: 1280, height: 840 });
  await page.evaluate(() => (document.documentElement.style.fontSize = "200%"));
  check(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
    "200% text resizing preserves page reflow",
  );
  await screenshot("text-200-percent");
  await page.evaluate(() => (document.documentElement.style.fontSize = ""));
  await page.emulateMedia({ reducedMotion: "reduce" });
  check(
    await page
      .locator("#launch-button")
      .evaluate((el) => getComputedStyle(el).transitionDuration === "0s"),
    "Reduced motion removes transitions",
  );
  const undersized = await page.evaluate(() =>
    [
      ...document.querySelectorAll(
        "button,a,select,input:not([type=checkbox]),summary,.check-hit",
      ),
    ]
      .filter(
        (el) =>
          el.getClientRects().length && !el.classList.contains("skip-link"),
      )
      .filter((el) => {
        const r = el.getBoundingClientRect();
        return r.width < 24 || r.height < 24;
      })
      .map((el) => el.outerHTML.slice(0, 180)),
  );
  check(
    undersized.length === 0,
    `Visible targets meet the 24px floor: ${JSON.stringify(undersized)}`,
  );
  await page.evaluate(() => (document.body.style.filter = "grayscale(1)"));
  await screenshot("greyscale");
  check(errors.length === 0, `No browser errors: ${errors.join("; ")}`);
  await fs.writeFile(
    path.join(output, "report.json"),
    JSON.stringify(
      { checks, contrast, audits, browserErrors: errors },
      null,
      2,
    ),
  );
  console.log(
    JSON.stringify(
      {
        passed: checks.length,
        axeScans: audits.length,
        contrastPairs: contrast.reduce((n, x) => n + x.pairs.length, 0),
        screenshots: output,
      },
      null,
      2,
    ),
  );
} finally {
  await browser.close();
  await new Promise((resolve) => server.close(resolve));
}
