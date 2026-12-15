import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const APPLY = process.argv.includes("--apply");
const dest = path.resolve(here, "../../ui");
const ui = path.resolve(here, "ui-before");
const read = (p) => fs.readFileSync(p, "utf8").replace(/\r\n/g, "\n");
const once = (text, from, to, label) => {
  const count = text.split(from).length - 1;
  if (count !== 1) throw Error(`${label}: expected 1 match, found ${count}`);
  return text.replace(from, () => to);
};
const every = (text, pattern, to, label) => {
  if (!pattern.test(text)) throw Error(`${label}: no match`);
  return text.replace(pattern, to);
};

const lum = (hex) => {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
};
const ratio = (a, b) => (Math.max(lum(a), lum(b)) + 0.05) / (Math.min(lum(a), lum(b)) + 0.05);
const SUBTLE = "#9298a3";
const EDGE = "#7a828f";
const checks = [
  ["subtle text on page", SUBTLE, "#181a1d", 4.5],
  ["subtle text on surface", SUBTLE, "#202226", 4.5],
  ["subtle text on input", SUBTLE, "#1c1e22", 4.5],
  ["subtle text on zebra row", SUBTLE, "#1b1d21", 4.5],
  ["subtle text on selected row", SUBTLE, "#242e3b", 4.5],
  ["control edge on page", EDGE, "#181a1d", 3],
  ["control edge on surface", EDGE, "#202226", 3],
  ["control edge on input", EDGE, "#1c1e22", 3],
];
for (const [label, fg, bg, min] of checks) {
  const r = ratio(fg, bg);
  if (r < min) throw Error(`${label}: ${r.toFixed(2)} is below ${min}`);
  console.log(`${r.toFixed(2).padStart(6)}  ${label}`);
}

let css = read(path.join(ui, "relay.css"));
css = once(
  css,
  `:root {
  color-scheme: dark;
  font:
    13px/1.45 "Segoe UI Variable",
    "Segoe UI",
    sans-serif;
  background: #181a1d;
  color: #e3e5e8;
  --surface: #202226;
  --control: #292c31;
  --border: #36393f;
  --line: #36393f;
  --muted: #a5a9b1;
  --accent: #91b6ee;
}`,
  `:root {
  color-scheme: dark;
  font-family: "Segoe UI Variable", "Segoe UI", sans-serif;
  font-size: 100%;
  line-height: 1.45;
  background: #181a1d;
  color: #e3e5e8;
  --surface: #202226;
  --control: #292c31;
  --border: #36393f;
  --line: #36393f;
  --muted: #a5a9b1;
  --text-subtle: ${SUBTLE};
  --edge: ${EDGE};
  --accent: #91b6ee;
  --text-xs: 0.75rem;
  --text-sm: 0.8125rem;
  --text-base: 0.875rem;
  --text-lg: 1rem;
  --text-xl: 1.25rem;
  --radius-sm: 4px;
  --radius-md: 8px;
}
body {
  font-size: var(--text-sm);
}
.skip {
  position: absolute;
  left: -9999px;
  top: 8px;
}
.skip:focus {
  left: 8px;
  z-index: 100;
  padding: 8px 12px;
  background: var(--surface);
  color: #fff;
  border: 1px solid var(--edge);
  border-radius: var(--radius-sm);
}`,
  "root tokens",
);
css = once(css, `border-radius: 5px;\n  width: 470px;`, `border-radius: var(--radius-md);\n  width: 470px;`, "dialog radius");
css = every(css, /#(858c97|89919e|838a96|8d929b|767d89|747c88)\b/g, "var(--text-subtle)", "greys");
css = every(css, /#(474c54|40444c)\b/g, "var(--edge)", "control edges");
css = every(css, /border-radius: (3|5|6)px/g, "border-radius: var(--radius-sm)", "small radii");
css = css.replace(/border-radius: 4px/g, "border-radius: var(--radius-sm)").replace(/border-radius: 8px/g, "border-radius: var(--radius-md)");
css = every(css, /font-size: (9|10|11|12)px/g, "font-size: var(--text-xs)", "xs sizes");
css = every(css, /font-size: 13px/g, "font-size: var(--text-sm)", "sm sizes");
css = every(css, /font-size: (14|15)px/g, "font-size: var(--text-base)", "base sizes");
css = every(css, /font-size: 17px/g, "font-size: var(--text-lg)", "lg size");
css = every(css, /font-size: (19|28)px/g, "font-size: var(--text-xl)", "xl sizes");
css = once(css, `font:\n    12px/1.5 Consolas,\n    monospace;`, `font:\n    var(--text-xs)/1.5 Consolas,\n    monospace;`, "result font");
css = once(css, `.events-head h2,\n.settings-panel h2 {`, `.events-head h1,\n.settings-panel h2 {`, "heading selector");
css = once(css, `width: 26px;\n  height: 26px;`, `width: 28px;\n  height: 28px;`, "icon button size");
css = once(css, `.section-title .icon-btn {\n  height: 23px;\n  width: 23px;\n}`, `.section-title .icon-btn {\n  height: 28px;\n  width: 28px;\n}`, "group plus size");
css = once(css, `.eyebrow {\n  display: none;\n}\n`, "", "dead eyebrow rule");
css += `
.events-head .sub {
  margin: 2px 0 0;
  color: var(--muted);
  font-size: var(--text-xs);
}
.tool-spacer {
  flex: 1;
}
.table-tools {
  flex-wrap: wrap;
}
.table-tools .search {
  flex: 0 1 320px;
}
.account-table th.balance-head {
  text-align: right;
}
.account-table td.check-cell,
.account-table th.check-cell {
  padding: 0;
}
.hit {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 40px;
  cursor: pointer;
}
input[type="checkbox"] {
  width: 16px;
  height: 16px;
}
.selection-actions .danger {
  margin-left: 16px;
}
.modal-actions.split {
  justify-content: space-between;
}
.toast {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}
.toast button {
  flex: none;
  min-height: 28px;
  padding: 0 8px;
  border: 1px solid currentColor;
  border-radius: var(--radius-sm);
  background: transparent;
  color: inherit;
}
#toasts {
  bottom: 16px;
  right: auto;
  left: 12px;
  max-width: 246px;
}
.toast {
  max-width: 246px;
}
.account-controls {
  display: flex;
  flex-direction: column;
}
.vault-caption {
  position: sticky;
  bottom: -16px;
  margin: auto -16px -16px;
  padding: 12px 16px;
  background: #181a1d;
  border-top: 1px solid var(--border);
}
.section-title.first-title {
  margin-top: 0;
}
/*proto*/
.proto-note {
  background: transparent;
  border: 0;
  padding: 0;
  white-space: nowrap;
  color: var(--accent);
  text-decoration: underline;
}
#notes {
  width: 620px;
}
#notes ol {
  margin: 0;
  padding-left: 20px;
  line-height: 1.7;
}
#notes li + li {
  margin-top: 6px;
}
`;

let js = read(path.join(ui, "app.js"));
js = once(
  js,
  `  node.textContent = text;
  $("#toasts").append(node);
  setTimeout(() => node.remove(), 6500);`,
  `  const message = document.createElement("span");
  message.textContent = text;
  node.append(message);
  [...$("#toasts").children].forEach((n) => {
    if (n.firstChild.textContent === text) n.remove();
  });
  if (error) {
    node.setAttribute("role", "alert");
    const dismiss = document.createElement("button");
    dismiss.textContent = "Dismiss";
    dismiss.addEventListener("click", () => node.remove());
    node.append(dismiss);
    $("#toasts").append(node);
    return;
  }
  $("#toasts").append(node);
  setTimeout(() => node.remove(), 6500);`,
  "toast",
);
js = once(
  js,
  `<div class="action-grid">\${button("Add account", "add", "plus")}\${button("Import", "import", "download")}\${button("Refresh", "refresh", "refresh")}\${button("Export", "export", "download")}</div>\n    <div class="section-title">Launch</div>`,
  `<div class="section-title first-title">Launch</div>`,
  "sidebar actions",
);
js = once(js, `title="Create a group">+</button>`, `aria-label="Create group" title="Create group">\${icon("plus")}</button>`, "group plus label");
js = once(
  js,
  `<div class="events-head"><h2>\${group ? esc(group) : "Accounts"}</h2><div class="heading-actions">\${button("Refresh expired accounts", "refreshExpired", "refresh", "small", state.sessionRefresh?.running ? "disabled" : "")}\${button("Open browser", "browserSelected", "globe", "small", selected.size === 1 ? "" : "disabled")}\${button("Edit selected", "editSelected", "", "small")}</div></div>`,
  `<div class="events-head"><div><h1>\${group ? esc(group) : "Accounts"}</h1><p class="sub">\${rows.length} shown of \${state.accounts.length}, \${online} online</p></div><div class="heading-actions">\${button("Add account", "add", "plus", "small")}\${button("Import accounts", "import", "download", "small")}\${button("Export accounts", "export", "download", "small")}</div></div>`,
  "heading",
);
js = once(
  js,
  `Robux ↓</option></select></div>`,
  `Robux ↓</option></select><span class="tool-spacer"></span>\${button("Check statuses", "refresh", "refresh", "small")}\${button("Refresh expired sessions", "refreshExpired", "refresh", "small", state.sessionRefresh?.running ? "disabled" : "")}</div>`,
  "toolbar",
);
js = once(
  js,
  `<th><input type="checkbox" id="select-all" aria-label="Select all visible accounts" \${rows.length && rows.every((a) => selected.has(a.id)) ? "checked" : ""}></th>`,
  `<th class="check-cell"><label class="hit"><input type="checkbox" id="select-all" aria-label="Select all visible accounts" \${rows.length && rows.every((a) => selected.has(a.id)) ? "checked" : ""}></label></th>`,
  "select-all hit area",
);
js = once(js, `<th>Robux</th>`, `<th class="balance-head">Robux</th>`, "robux head");
js = once(
  js,
  `<td><input type="checkbox" data-select="\${a.id}" aria-label="Select \${esc(name(a))}" \${selected.has(a.id) ? "checked" : ""}></td>`,
  `<td class="check-cell"><label class="hit"><input type="checkbox" data-select="\${a.id}" aria-label="Select \${esc(name(a))}" \${selected.has(a.id) ? "checked" : ""}></label></td>`,
  "row checkbox hit area",
);
js = once(js, `<button class="icon-btn" title="Edit account" data-action="edit" data-id="\${a.id}">···</button>`, `<button class="icon-btn" aria-label="Edit \${esc(name(a))}" title="Edit account" data-action="edit" data-id="\${a.id}">···</button>`, "row menu label");
js = once(
  js,
  `\${selected.size ? button("Stop selected", "stop", "stop", "small") + button("Remove", "remove", "", "small") : ""}`,
  `\${selected.size === 1 ? button("Edit account", "editSelected", "", "small") + button("Open browser", "browserSelected", "globe", "small") : ""}\${selected.size ? button("Stop selected", "stop", "stop", "small") + button("Remove from Orbit", "remove", "", "small danger") : ""}`,
  "selection actions",
);
js = once(js, `<div class="modal-actions">\${button("Delete group", "confirmDeleteGroup", "", "danger")}`, `<div class="modal-actions split">\${button("Delete group", "confirmDeleteGroup", "", "danger")}`, "group dialog split");
js = once(js, `NEXUS + DESKTOP`, `Nexus and desktop`, "all-caps label");

if (APPLY) css = css.replace(/\/\*proto\*\/[\s\S]*$/, "");
let html = read(path.join(ui, "index.html"));
if (!APPLY) {
  html = every(html, /\s*<meta\s+http-equiv="Content-Security-Policy"[\s\S]*?\/>/, "", "csp");
  html = once(html, `<link rel="stylesheet" href="relay.css" />`, `<style>\n${css}</style>`, "inline css");
  html = once(html, `<script src="app.js" defer></script>`, "", "script tag");
  html = once(html, `<title>Orbit</title>`, `<title>Orbit audit prototype</title>`, "title");
}
html = once(html, `<div class="app-shell">`, `<a class="skip" href="#main">Skip to main content</a>\n    <div class="app-shell">`, "skip link");
html = every(html, /\s*<footer>[\s\S]*?<\/footer>/, "", "footer");
if (!APPLY) html = once(
  html,
  `Idle\n        </div>\n      </header>`,
  `Idle\n        </div>\n        <button id="notes-open" class="proto-note">Prototype notes</button>\n      </header>`,
  "header note",
);
js = once(js, `  $("#footer-status").textContent = "Working…";\n`, "", "footer working");
js = once(js, `    $("#footer-status").textContent = "Ready";\n`, "", "footer ready");
const notes = `
    <dialog id="notes">
      <div class="modal-head"><h2>Prototype notes</h2></div>
      <div class="modal-body">
        <p class="intro">This is Orbit's real interface code with the audit changes applied, running against fake data. Nothing launches and no files are read or written. Item numbers match the audit.</p>
        <ol>
          <li><b>1, 2.</b> Control edges and placeholders now pass contrast (3:1 and 4.5:1).</li>
          <li><b>3.</b> The group "+" and each row's "…" button have accessible names.</li>
          <li><b>4.</b> Try Launch with a "Needs login" account selected: errors stay until dismissed.</li>
          <li><b>5.</b> Checkboxes sit in 40px-tall hit areas, icon buttons are 28px.</li>
          <li><b>6.</b> The page heading is now an h1.</li>
          <li><b>7 to 10.</b> Colours, radii and text sizes come from tokens. Nothing is below 12px, and text scales with browser settings.</li>
          <li><b>11.</b> "Refresh" is split into Check statuses, Refresh expired sessions and Refresh sign-in. Import and Export name their object.</li>
          <li><b>12.</b> Open browser and Edit account appear only when exactly one account is selected.</li>
          <li><b>13.</b> In Manage group, Delete group is separated from Save name.</li>
          <li><b>14, 15.</b> Robux header aligns with its numbers. Search, sort and status checks share one toolbar.</li>
          <li><b>16.</b> Account tools moved out of the sidebar, so Launch and Groups fit without scrolling.</li>
          <li><b>Skip link.</b> Press Tab once from the top of the page.</li>
        </ol>
        <div class="modal-actions"><button class="button primary">Close</button></div>
      </div>
    </dialog>`;
if (!APPLY) html = once(html, `<dialog id="modal">`, `${notes}\n    <dialog id="modal">`, "notes dialog");
if (!APPLY) html = once(html, `</body>`, `<script>\n${read(path.join(here, "mock.js"))}</script>\n    <script>\n${js}</script>\n  </body>`, "scripts");

if (APPLY) {
  fs.writeFileSync(path.join(dest, "relay.css"), css);
  fs.writeFileSync(path.join(dest, "app.js"), js);
  fs.writeFileSync(path.join(dest, "index.html"), html);
  console.log("applied to ui/relay.css, app.js, index.html");
} else {
  const out = path.join(here, "Orbit-audit-prototype.html");
  fs.writeFileSync(out, html);
  console.log(`wrote ${out} (${html.length} bytes)`);
}
