import assert from "node:assert/strict";
import fs from "node:fs/promises";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.resolve(here, "../ui");
const screenshots = path.join(here, "screenshots");
await fs.mkdir(screenshots, { recursive: true });
const assets = new Map([
  ["/", ["index.html", "text/html"]],
  ["/app.js", ["app.js", "text/javascript"]],
  ["/toolbar.html",["toolbar.html","text/html"]],
  ["/tools.js",["tools.js","text/javascript"]],
  ["/tools.css",["tools.css","text/css"]],
  ["/relay.css", ["relay.css", "text/css"]],
]);
const server = http.createServer(async (request, response) => {
  const asset = assets.get(new URL(request.url, "http://localhost").pathname);
  if (!asset) {
    response.writeHead(404).end();
    return;
  }
  response.writeHead(200, { "Content-Type": asset[1] });
  response.end(await fs.readFile(path.join(ui, asset[0])));
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const browser = await chromium.launch({ channel: "msedge", headless: true });
let checks = 0;
const check = (value, description) => {
  assert.ok(value, description);
  checks++;
};
const errors = [];
try {
  const page = await browser.newPage({
    viewport: { width: 1080, height: 680 },
  });
  page.on("pageerror", (error) => errors.push(error.message));
  await page.addInitScript(() => {
    const listeners = [];
    const fixture = {
      accounts: Array.from({ length: 120 }, (_, index) => ({
        id: `00000000-0000-4000-8000-${String(index + 1).padStart(12, "0")}`,
        userId: 50000 + index,
        username: `account_${String(index).padStart(3, "0")}`,
        displayName:
          ["Marlow", "Northstar", "Cedar", "Harbor"][index % 4] +
          " " +
          String(index).padStart(3, "0"),
        alias: "",
        description: "",
        fields: {},
        group: ["Main", "Trading", "Archive"][index % 3],
        status:
          index % 11 === 0
            ? "Needs login"
            : index % 10 === 0
              ? "Running"
              : "Unchecked",
        running: index % 10 === 0 && index % 11 !== 0,
        connected: index === 2,
        lastError: index % 11 === 0 ? "Session expired. Sign in again." : "",
        robux: index % 4 === 0 ? index * 17 : null,
        lastUse: null,
        placeId: 0,
        jobId: "",
        autoRelaunch: false,
        relaunchSeconds: 60,
      })),
      groups: [],
      games: [
        {
          placeId: 189707,
          name: "Saved experience",
          creator: "Example studio",
          favorite: true,
          image: "",
          players: 123,
        },
      ],
      settings: {
        launchDelay: 8,
        multiInstance: true,
        hideUsernames: false,
        accent: "blue",
      },
      activity: [],
      demo: true,
      version: "0.1.1",
      passwords: { count: 4, available: true },
      sessionRefresh: { running: false, total: 0 },
      backups: { enabled: false },
    };
    window.__preview = {
      requests: [],
      fixture,
      push() {
        listeners.forEach((listener) =>
          listener({ data: { type: "state", data: structuredClone(fixture) } }),
        );
      },
    };
    window.__bridge = {
      addEventListener(_, listener) {
        listeners.push(listener);
      },
      postMessage(message) {
        window.__preview.requests.push(message);
        let error = "";
        const { name, oldName, ids } = message.payload;
        const names = () => [
          ...new Set([
            ...fixture.groups,
            ...fixture.accounts.map((a) => a.group),
          ]),
        ];
        if (message.action === "createGroup") {
          if (!name || names().includes(name))
            error = "A group with that name already exists.";
          else fixture.groups.push(name);
        }
        if (message.action === "renameGroup") {
          if (name !== oldName && names().includes(name))
            error = "A group with that name already exists.";
          else {
            fixture.groups = fixture.groups.filter(
              (value) => value !== oldName,
            );
            fixture.groups.push(name);
            fixture.accounts.forEach((a) => {
              if (a.group === oldName) a.group = name;
            });
          }
        }
        if (message.action === "deleteGroup") {
          fixture.groups = fixture.groups.filter((value) => value !== name);
          fixture.accounts.forEach((a) => {
            if (a.group === name) a.group = "";
          });
        }
        if (message.action === "setGroup")
          fixture.accounts.forEach((a) => {
            if (ids.includes(a.id)) a.group = name;
          });
        const data =
          message.action === "state"
            ? structuredClone(fixture)
            : message.action === "launch"
              ? { failed: 0, launched: message.payload.ids.length }
              : null;
        queueMicrotask(() =>
          listeners.forEach((listener) =>
            listener({
              data: { type: "result", id: message.id, ok: !error, error, data },
            }),
          ),
        );
      },
    };
  });
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.locator(".account-table tbody tr").first().waitFor();
  check(
    await page.locator("header .brand").isVisible(),
    "Original navigation brand restored",
  );
  check(
    (await page.locator(".account-controls .action-grid").count()) === 0 &&
      (await page
        .locator(".accounts-panel .heading-actions [data-action]")
        .allTextContents()).join("|") ===
        "Add account|Import accounts|Export accounts" &&
      (await page
        .locator(".accounts-panel .table-tools [data-action]")
        .allTextContents()).join("|") ===
        "Check statuses|Refresh expired" &&
      (await page
        .getByRole("button", { name: "Refresh expired sessions" })
        .count()) === 1,
    "Account actions sit in the accounts panel with distinct names",
  );
  check(
    (await page.locator("footer").count()) === 0 &&
      (await page.locator(".vault-caption").isVisible()),
    "No footer bar and the vault caption stays visible",
  );
  check(
    (await page.locator("main h1").first().innerText()) === "Accounts",
    "Accounts page has an h1",
  );
  check(
    (await page.getByRole("button", { name: "Create group" }).count()) === 1,
    "Group plus button has an accessible name",
  );
  check(
    (await page.locator(".account-controls #launch-place").isVisible()) &&
      (await page.locator(".account-controls #launch-mode").isVisible()),
    "Launch fields are back in the sidebar",
  );
  check(
    (await page.locator("#launch-drawer").count()) === 0,
    "Later launch drawer removed",
  );
  check(
    (await page.locator(".account-table tbody tr").count()) === 120,
    "All fixture accounts render",
  );
  check(
    (await page.locator('[data-action="browserSelected"]').count()) === 0,
    "Open browser is absent with no selection",
  );
  await page.locator("[data-select]").nth(0).check();
  check(
    await page.locator('[data-action="browserSelected"]').isEnabled(),
    "Selecting one account shows Open browser",
  );
  await page.locator('[data-action="edit"]').first().click();
  await page.locator("#modal summary").first().click();
  await page.locator("#edit-mode").selectOption("private");
  await page.locator("#edit-job").fill("12345678901234567890");
  await page.locator("#edit-mode").selectOption("follow");
  check(await page.locator("#edit-user").isVisible() && await page.locator("#edit-place").isHidden(), "Follow relaunch shows the user field");
  await page.locator("#edit-mode").selectOption("game");
  check(await page.locator("#edit-job").inputValue() === "" && await page.locator("#edit-user").isHidden(), "Changing relaunch mode clears the previous server");
  await page.keyboard.press("Escape");
  await page.locator("[data-select]").nth(1).check();
  check(
    (await page.locator('[data-action="browserSelected"]').count()) === 0,
    "Multiple selection hides the single-account browser action",
  );
  await page.locator("#launch-place").fill("189707");
  await page.locator(".launch-button").click();
  await page.waitForFunction(() =>
    window.__preview.requests.some((request) => request.action === "launch"),
  );
  let request = await page.evaluate(
    () =>
      window.__preview.requests
        .filter((request) => request.action === "launch")
        .at(-1).payload,
  );
  check(
    request.ids.length === 2 &&
      request.placeId === 189707 &&
      request.userId === 0,
    "Sidebar launches use the selected accounts and place",
  );
  await page.locator("#launch-mode").selectOption("private");
  await page.locator("#launch-job").fill("12345678901234567890");
  await page.locator("#launch-mode").selectOption("game");
  check(await page.locator("#launch-job").inputValue() === "", "Public launches discard private invites");
  await page.locator("#launch-job").fill("example-job");
  await page.locator("#launch-mode").selectOption("follow");
  await page.locator("#launch-place").fill("45678");
  await page.locator(".launch-button").click();
  await page.waitForFunction(
    () =>
      window.__preview.requests.filter((request) => request.action === "launch")
        .length === 2,
  );
  request = await page.evaluate(
    () =>
      window.__preview.requests
        .filter((request) => request.action === "launch")
        .at(-1).payload,
  );
  check(
    request.mode === "follow" && request.jobId === "" &&
      request.userId === 45678 &&
      request.placeId === 0,
    "Follow mode keeps its separate user ID",
  );
  await page.locator("#launch-mode").selectOption("game");
  await page.locator("#launch-place").fill("189707");
  await page.locator("#search").fill("Cedar 002");
  await page.evaluate(() => window.__preview.push());
  check(
    (await page.locator("#search").inputValue()) === "Cedar 002" &&
      (await page.locator("[data-select]").count()) === 1,
    "Search input survives background state updates",
  );
  await page.locator("#search").fill("");
  await page.locator(".table-wrap").evaluate((el) => {
    el.scrollTop = 600;
  });
  await page.evaluate(() => window.__preview.push());
  check(
    (await page.locator(".table-wrap").evaluate((el) => el.scrollTop)) === 600,
    "Table scrolling survives state updates",
  );
  check(
    (await page.locator("#launch-place").inputValue()) === "189707",
    "Launch draft survives state updates",
  );
  await page.locator(".table-wrap").evaluate((el) => {
    el.scrollTop = 0;
  });
  await page.locator('[data-group="Trading"]').click();
  check(
    (await page.locator("[data-select]").count()) === 40,
    "Sidebar group filtering works",
  );
  await page.locator('[data-group=""]').click();
  await page.locator('[data-action="newGroup"]').click();
  await page.locator("#group-name").fill("Fresh");
  await page.locator('[data-action="createGroup"]').click();
  await page.locator('[data-group="Fresh"]').waitFor();
  check(
    await page.locator('[data-group="Fresh"]').isVisible(),
    "Working group creation retained",
  );
  await page.locator('[data-action="newGroup"]').click();
  await page.locator('[data-action="manageGroup"][data-name="Fresh"]').click();
  await page.locator("#group-name").fill("Renamed");
  await page.locator('[data-action="renameGroup"]').click();
  await page.locator('[data-group="Renamed"]').waitFor();
  check(
    await page.locator('[data-group="Renamed"]').isVisible(),
    "Group management retained through the plus menu",
  );
  await page.locator('[data-action="newGroup"]').click();
  await page
    .locator('[data-action="manageGroup"][data-name="Renamed"]')
    .click();
  await page.locator('[data-action="confirmDeleteGroup"]').click();
  await page.locator('[data-action="deleteGroup"]').click();
  await page.locator("#modal").waitFor({ state: "hidden" });
  check(
    (await page.locator('[data-group="Renamed"]').count()) === 0,
    "Group deletion retained",
  );
  const blue = await page
    .locator(".launch-button")
    .evaluate((el) => getComputedStyle(el).backgroundColor);
  await page.evaluate(() => {
    window.__preview.fixture.settings.accent = "violet";
    window.__preview.push();
  });
  check(
    await page.locator(".launch-button").evaluate((el, blue) => {
      const style = getComputedStyle(el);
      return (
        style.backgroundColor !== blue &&
        style.backgroundImage === "none" &&
        style.boxShadow === "none"
      );
    }, blue),
    "Restored Launch button remains flat and follows the theme",
  );
  await page.locator("#select-all").check();
  await page.locator("#select-all").uncheck();
  await page.evaluate(() =>
    document.querySelectorAll(".toast").forEach((el) => el.remove()),
  );
  await page.screenshot({ path: path.join(screenshots, "restored.png") });
  await page.setViewportSize({ width: 860, height: 560 });
  check(
    await page.evaluate(() => document.body.scrollWidth <= innerWidth),
    "Restored layout has no page overflow at 860px",
  );
  await page.screenshot({
    path: path.join(screenshots, "restored-narrow.png"),
  });
  await page.setViewportSize({ width: 1080, height: 680 });
  await page.evaluate(() => {
    window.__preview.fixture.groups = ["Default"];
    window.__preview.fixture.accounts.forEach((a) => {
      a.group = "Default";
    });
    window.__preview.push();
  });
  await page.locator('[data-group="Default"]').click();
  await page.locator('[data-action="newGroup"]').click();
  await page
    .locator('[data-action="manageGroup"][data-name="Default"]')
    .click();
  check(
    await page.locator('[data-action="confirmDeleteGroup"]').isEnabled(),
    "Default can be deleted like any other group",
  );
  await page.locator('[data-action="confirmDeleteGroup"]').click();
  await page.locator('[data-action="deleteGroup"]').click();
  await page.locator("#modal").waitFor({ state: "hidden" });
  check(
    (await page.locator(".groups-list [data-group]").count()) === 1 &&
      (
        await page.locator('.groups-list [data-group=""]').innerText()
      ).startsWith("No group"),
    "Only No group remains after deleting the last group",
  );
  check(
    (await page.locator("[data-select]").count()) === 120 &&
      (await page.locator(".group-tag").allTextContents()).every(
        (value) => value === "No group",
      ),
    "Deleting Default keeps every account ungrouped",
  );
  await page.evaluate(() => window.__preview.push());
  check(
    (await page.locator('[data-group="Default"]').count()) === 0 &&
      !(await page.locator(".groups-list").innerText()).includes(
        "All accounts",
      ),
    "State updates do not recreate Default or All accounts",
  );
  await page.locator('[data-action="newGroup"]').click();
  check(
    (await page.locator(".group-management-row").count()) === 0,
    "Ungrouped accounts do not create a blank group in the manager",
  );
  await page.getByRole("button", { name: "Close dialog", exact: true }).click();
  await page.evaluate(() =>
    document.querySelectorAll(".toast").forEach((el) => el.remove()),
  );
  await page.screenshot({ path: path.join(screenshots, "no-group.png") });
  const toolbar = await browser.newPage({ viewport: { width: 640, height: 136 } });
  toolbar.on("pageerror", error => errors.push(error.message));
  await toolbar.addInitScript(() => {
    let listener;
    window.__toolbarCalls=[];
    window.__bridge={addEventListener:(_,handler)=>{listener=handler;},postMessage:request=>{
      window.__toolbarCalls.push(request);
      queueMicrotask(()=>listener({data:{type:'result',id:request.id,ok:true,data:null}}));
    }};
    window.__toolbarDeliver=data=>listener({data});
  });
  await toolbar.goto(`http://127.0.0.1:${server.address().port}/toolbar.html`);
  await toolbar.evaluate(()=>window.__toolbarDeliver({type:'toolbar',tabs:[{id:1,title:'Roblox',url:'https://www.roblox.com/home'},{id:2,title:'<img src=x onerror="window.__tabXss=1">',url:'https://example.com/'}],activeTab:1,url:'https://www.roblox.com/home',canTabs:true}));
  check(await toolbar.getByRole('tab').count()===2,'Account browser renders its tab list');
  check(await toolbar.locator('#tabs img').count()===0 && !await toolbar.evaluate(()=>window.__tabXss),'Page titles remain text, not HTML');
  await toolbar.getByRole('button',{name:'New tab',exact:true}).click();
  check(await toolbar.evaluate(()=>window.__toolbarCalls.some(c=>c.action==='newTab')),'New tab sends its native command');
  await toolbar.getByRole('tab',{name:'Roblox',exact:true}).click();
  check(await toolbar.evaluate(()=>window.__toolbarCalls.some(c=>c.action==='selectTab'&&c.payload.tabId===1)),'Switching tabs targets a stable tab ID');
  await toolbar.getByRole('button',{name:'Close Roblox',exact:true}).click();
  check(await toolbar.evaluate(()=>window.__toolbarCalls.some(c=>c.action==='closeTab'&&c.payload.tabId===1)),'Closing a tab targets the requested tab');
  await toolbar.getByRole('textbox',{name:'Website address'}).fill('https://example.com/new');
  await toolbar.evaluate(()=>window.__toolbarDeliver({type:'toolbar',url:'https://www.roblox.com/home'}));
  check(await toolbar.locator('#address').inputValue()==='https://example.com/new','Navigation updates preserve an address being typed');
  await toolbar.locator('#address').press('Enter');
  check(await toolbar.evaluate(()=>window.__toolbarCalls.some(c=>c.action==='navigate'&&c.payload.url==='https://example.com/new')),'Entering a link navigates the active native tab');
  check(await toolbar.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'Browser toolbar fits the narrow window');
  await toolbar.screenshot({path:path.join(screenshots,'browser-toolbar.png')});
  await toolbar.close();
  check(errors.length === 0, `No browser errors: ${errors.join("; ")}`);
  console.log(
    JSON.stringify(
      { passed: checks, screenshots, browserErrors: errors },
      null,
      2,
    ),
  );
} finally {
  await browser.close();
  await new Promise((resolve) => server.close(resolve));
}
