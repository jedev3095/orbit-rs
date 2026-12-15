"use strict";
const $ = (selector) => document.querySelector(selector);
const esc = (value) =>
  String(value ?? "").replace(
    /[&<>"']/g,
    (c) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
        c
      ],
  );
const seed = [
  ["Kestrel", "kestrel_workshop", "Building", "ready", 184, 0],
  ["Sora", "sora_builds", "Building", "running", 0, 0],
  ["Quiet birch", "quiet_birch", "", "unchecked", null, 3],
  ["Mina's test account", "mina_test_04", "Building", "expired", null, 12],
  ["Night bus", "night_bus_7", "Trading", "ready", 1264, 1],
  ["Ayo", "ayo_studio", "Building", "ready", 43, 4],
  [
    "An unusually long display name for checking the account column",
    "long_account_name_for_layout_checks",
    "",
    "unchecked",
    null,
    17,
  ],
  ["Fern", "fern_archive", "Archive", "expired", 0, 46],
  ["Renée", "renee_makes", "Trading", "ready", 508, 2],
  ["Niko", "niko_alt_2", "", "unchecked", null, null],
  ["Lumen", "lumen_afterhours", "Trading", "ready", 19267, 6],
  ["Zee", "zee_03", "Building", "ready", 7, 0],
  ["Paper kite", "paper_kite", "Archive", "unchecked", null, 31],
  ["Haru", "haru_smallworld", "", "expired", null, 8],
  ["Theo / mobile", "theo_mobile", "", "ready", 92, 5],
  ["April rain", "april_rain_86", "Archive", "ready", 0, 61],
  ["Özlem", "ozlem_models", "Building", "unchecked", null, null],
  ["Rook", "rook_trade", "Trading", "ready", 328, 1],
];
let serial = 0;
function makeAccounts(count = seed.length) {
  return Array.from({ length: count }, (_, i) => {
    const [display, username, group, session, balance, days] =
      seed[i % seed.length];
    return {
      id: String(++serial),
      display,
      username: username + (i >= seed.length ? `_${i + 1}` : ""),
      group,
      session,
      balance,
      lastUse: days == null ? null : Date.now() - days * 86400000,
    };
  });
}
let accounts = makeAccounts();
let groups = new Set(accounts.map((a) => a.group).filter(Boolean));
let selected = new Set();
let activity = [];
let removed = null;
let queueToken = 0;
let queueRunning = false;
let scenario = "mixed";
let pageNumber = 1;
let view = "accounts";
let query = "";
let groupFilter = "all";
let sort = "name";
let lastTrigger = null;
let dialogAction = null;
const pageSize = 25;
const sessionLabels = {
  ready: "Ready",
  running: "Running",
  expired: "Sign-in required",
  unchecked: "Not checked",
  launching: "Demo launching",
  failed: "Launch failed",
};

function readLocation() {
  const params = new URLSearchParams(location.search);
  view = ["accounts", "places", "activity", "settings"].includes(
    params.get("view"),
  )
    ? params.get("view")
    : "accounts";
  query = params.get("q") || "";
  groupFilter = params.get("group") || "all";
  sort = ["name", "recent", "balance"].includes(params.get("sort"))
    ? params.get("sort")
    : "name";
  pageNumber = Math.max(1, Number(params.get("page")) || 1);
  $("#account-search").value = query;
  $("#account-sort").value = sort;
}
function saveLocation(push = false) {
  const url = new URL(location.href);
  url.search = "";
  if (view !== "accounts") url.searchParams.set("view", view);
  if (query) url.searchParams.set("q", query);
  if (groupFilter !== "all") url.searchParams.set("group", groupFilter);
  if (sort !== "name") url.searchParams.set("sort", sort);
  if (pageNumber > 1) url.searchParams.set("page", String(pageNumber));
  url.hash = "";
  try {
    history[push ? "pushState" : "replaceState"](null, "", url);
  } catch {}
}
function feedback(message) {
  $("#feedback").textContent = message;
}
function log(message) {
  activity.unshift({ time: new Date(), message });
  feedback(message);
  if (view === "activity") renderActivity();
}
function filteredAccounts() {
  const needle = query.trim().toLocaleLowerCase("en-GB");
  return accounts
    .filter(
      (a) =>
        (groupFilter === "all" ||
          (groupFilter === "none"
            ? !a.group
            : a.group === groupFilter.slice(6))) &&
        `${a.display} ${a.username} ${a.group}`
          .toLocaleLowerCase("en-GB")
          .includes(needle),
    )
    .sort((a, b) =>
      sort === "recent"
        ? (b.lastUse || 0) - (a.lastUse || 0)
        : sort === "balance"
          ? (b.balance ?? -1) - (a.balance ?? -1)
          : a.display.localeCompare(b.display, "en-GB"),
    );
}
function currentRows() {
  const filtered = filteredAccounts();
  return filtered.slice((pageNumber - 1) * pageSize, pageNumber * pageSize);
}
function dateLabel(value) {
  if (!value) return "Never";
  const days = Math.floor((Date.now() - value) / 86400000);
  return days === 0
    ? "Today"
    : days === 1
      ? "Yesterday"
      : new Intl.DateTimeFormat("en-GB", {
          day: "numeric",
          month: "short",
        }).format(value);
}
function sessionMarkup(account) {
  const label = sessionLabels[account.session] || "Not checked";
  if (account.session === "expired" || account.session === "failed") {
    return `<button class="session-button" data-action="session" data-id="${account.id}" aria-label="${esc(label)} for ${esc(account.display)}">${esc(label)}</button>`;
  }
  return `<span class="session ${esc(account.session)}">${esc(label)}</span>`;
}
function renderGroups() {
  if (
    groupFilter !== "all" &&
    groupFilter !== "none" &&
    !groups.has(groupFilter.slice(6))
  )
    groupFilter = "all";
  const rows = groups.size
    ? [
        ["all", "All accounts", accounts.length],
        ...[...groups]
          .sort()
          .map((g) => [
            "group:" + g,
            g,
            accounts.filter((a) => a.group === g).length,
          ]),
      ]
    : [["all", "No group", accounts.length]];
  if (groups.size && accounts.some((a) => !a.group))
    rows.push(["none", "No group", accounts.filter((a) => !a.group).length]);
  $("#groups").innerHTML = rows
    .map(
      ([value, label, count]) =>
        `<button type="button" data-group="${esc(value)}" aria-pressed="${groupFilter === value}"><span>${esc(label)}</span><span class="group-count">${count.toLocaleString("en-GB")}</span></button>`,
    )
    .join("");
}
function renderAccounts() {
  const focusedSelection = document.activeElement?.dataset.select;
  const filtered = filteredAccounts();
  const pages = Math.max(1, Math.ceil(filtered.length / pageSize));
  pageNumber = Math.min(pageNumber, pages);
  const rows = currentRows();
  $("#account-rows").innerHTML = rows
    .map(
      (a) => `<tr class="${selected.has(a.id) ? "selected" : ""}">
    <td><label class="check-hit"><input type="checkbox" data-select="${a.id}" aria-label="Select ${esc(a.display)}" ${selected.has(a.id) ? "checked" : ""}></label></td>
    <td><div class="account-name" title="${esc(a.display)}">${esc(a.display)}</div><span class="account-handle" title="@${esc(a.username)}">@${esc(a.username)}</span></td>
    <td>${sessionMarkup(a)}</td><td>${esc(a.group || "No group")}</td><td class="number ${a.balance == null ? "muted" : ""}">${a.balance == null ? "Unknown" : a.balance.toLocaleString("en-GB") + " R$"}</td>
    <td class="last-used">${dateLabel(a.lastUse)}</td><td><button type="button" class="row-action" data-action="edit" data-id="${a.id}" aria-label="Edit ${esc(a.display)}">Edit</button></td></tr>`,
    )
    .join("");
  const empty = filtered.length === 0;
  $("#table-scroll").hidden = empty || scenario === "loading";
  $("#empty-state").hidden = !empty || scenario === "loading";
  $("#loading-message").hidden = scenario !== "loading";
  $("#offline-message").hidden = scenario !== "offline";
  $("#empty-title").textContent = accounts.length
    ? "No matching accounts"
    : "No accounts yet";
  $("#empty-copy").textContent = accounts.length
    ? "Try another name or clear the filters."
    : "Add a sample account to try selection and launch settings.";
  $("#empty-action").textContent = accounts.length
    ? "Clear filters"
    : "Add sample account";
  $("#result-count").textContent =
    scenario === "loading"
      ? "Waiting for sample data"
      : empty
        ? "0 accounts"
        : `${(pageNumber - 1) * pageSize + 1}–${Math.min(pageNumber * pageSize, filtered.length)} of ${filtered.length.toLocaleString("en-GB")} accounts`;
  $("#page-count").textContent = `Page ${pageNumber} of ${pages}`;
  $("#previous-page").disabled = pageNumber <= 1 || scenario === "loading";
  $("#next-page").disabled = pageNumber >= pages || scenario === "loading";
  const checked = rows.filter((a) => selected.has(a.id)).length;
  $("#select-page").checked = rows.length > 0 && checked === rows.length;
  $("#select-page").indeterminate = checked > 0 && checked < rows.length;
  $("#select-page").disabled = !rows.length;
  $("#selection-bar").hidden = !selected.size;
  $("#selected-count").textContent = `${selected.size} selected`;
  const editButton = $('[data-action="edit-selected"]');
  editButton.hidden = selected.size !== 1;
  renderGroups();
  renderSelection();
  saveLocation();
  if (focusedSelection)
    document
      .querySelector(`[data-select="${focusedSelection}"]`)
      ?.focus({ preventScroll: true });
}
function destination() {
  if ($("#launch-mode").value === "follow")
    return $("#user-id").value
      ? `Follow user ${$("#user-id").value}`
      : "Choose a user to follow";
  if ($("#experience").value === "custom")
    return $("#place-id").value
      ? `Place ${$("#place-id").value}`
      : "Enter a place ID";
  return $("#experience").selectedOptions[0].textContent;
}
function renderSelection() {
  const names = accounts
    .filter((a) => selected.has(a.id))
    .map((a) => a.display);
  $("#selection-summary").textContent = names.length
    ? names.length === 1
      ? names[0]
      : `${names.length} accounts selected`
    : "No accounts selected";
  $("#destination-summary").textContent = destination();
  $("#launch-button").textContent = queueRunning
    ? "Demo queue running"
    : names.length
      ? `Launch ${names.length} account${names.length === 1 ? "" : "s"}`
      : "Launch accounts";
  $("#launch-button").disabled = queueRunning;
  $("#cancel-launch").hidden = !queueRunning;
}
function renderView() {
  document.querySelectorAll("[data-view]").forEach((a) => {
    if (a.dataset.view === view) a.setAttribute("aria-current", "page");
    else a.removeAttribute("aria-current");
  });
  ["accounts", "places", "activity", "settings"].forEach((v) => {
    $(`#${v}-view`).hidden = v !== view;
  });
  $("#page-title").textContent = {
    accounts: "Accounts",
    places: "Places",
    activity: "Activity",
    settings: "Settings",
  }[view];
  $("#page-caption").textContent = {
    accounts: `${accounts.length.toLocaleString("en-GB")} sample accounts`,
    places: "Example destinations. No Roblox requests.",
    activity: "Actions taken in this prototype only.",
    settings: "Local preferences for this preview.",
  }[view];
  $("#add-account").hidden = view !== "accounts";
  if (view === "activity") renderActivity();
  if (view === "places") renderPlaces();
  renderAccounts();
}
function go(next) {
  if (view !== next) {
    view = next;
    saveLocation(true);
  }
  renderView();
}
function renderPlaces() {
  $("#places-view").innerHTML =
    `<ul class="place-list"><li><div><strong>Saved experience</strong><p>Place ID 189707. Included from the Orbit brief.</p></div><button type="button" data-place="189707">Choose experience</button></li><li><div><strong>Workshop island</strong><p>Fictional sample destination for this prototype.</p></div><button type="button" data-place="workshop">Choose experience</button></li></ul>`;
}
function renderActivity() {
  $("#activity-view").innerHTML = activity.length
    ? `<ol class="activity-list">${activity.map((a) => `<li><time datetime="${a.time.toISOString()}">${new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit" }).format(a.time)}</time>${esc(a.message)}</li>`).join("")}</ol><button type="button" data-action="clear-activity">Clear activity</button>`
    : `<div class="empty-state"><h2>No prototype activity yet</h2><p>Sample edits and simulated launches will appear here.</p><button type="button" data-action="go-accounts">View accounts</button></div>`;
}
function openDialog(title, content, submitLabel, action) {
  lastTrigger = document.activeElement;
  $("#dialog-title").textContent = title;
  $("#dialog-content").innerHTML = content;
  $("#dialog-submit").textContent = submitLabel;
  $("#dialog-error").hidden = true;
  dialogAction = action;
  $("#dialog").showModal();
  $("#dialog-content input, #dialog-content select")?.focus();
}
function closeDialog() {
  $("#dialog").close();
}
function dialogError(text, fieldId) {
  const node = $("#dialog-error");
  node.textContent = text;
  node.hidden = false;
  node.focus();
  if (fieldId) {
    const input = $(`#${fieldId}`);
    input.setAttribute("aria-invalid", "true");
    input.setAttribute("aria-describedby", "dialog-error");
  }
  return false;
}
function editAccount(id) {
  const account = accounts.find((a) => a.id === id);
  if (!account) return;
  openDialog(
    "Edit sample account",
    `<label for="edit-name">Display name</label><input id="edit-name" value="${esc(account.display)}" autocomplete="off"><label for="edit-group">Group</label><select id="edit-group"><option value="">No group</option>${[
      ...groups,
    ]
      .sort()
      .map(
        (g) =>
          `<option ${account.group === g ? "selected" : ""}>${esc(g)}</option>`,
      )
      .join(
        "",
      )}</select><p class="muted">Username: @${esc(account.username)}</p>`,
    "Save changes",
    () => {
      if (!$("#edit-name").value.trim())
        return dialogError("Enter a display name.", "edit-name");
      account.display = $("#edit-name").value.trim();
      account.group = $("#edit-group").value;
      log(`Saved sample account ${account.display}.`);
      renderView();
      return true;
    },
  );
}
function addAccount() {
  openDialog(
    "Add sample account",
    `<p class="muted">This adds a sample row. No sign-in or password is needed.</p><label for="new-name">Display name</label><input id="new-name" autocomplete="off" maxlength="80"><label for="new-username">Username</label><input id="new-username" autocomplete="off" aria-describedby="username-help"><p id="username-help" class="muted">Use 3–40 letters, numbers or underscores.</p>`,
    "Add sample account",
    () => {
      const display = $("#new-name").value.trim(),
        username = $("#new-username").value.trim();
      if (!display) return dialogError("Enter a display name.", "new-name");
      if (!/^[A-Za-z0-9_]{3,40}$/.test(username))
        return dialogError(
          "Use 3–40 letters, numbers or underscores for the username.",
          "new-username",
        );
      if (
        accounts.some(
          (a) => a.username.toLowerCase() === username.toLowerCase(),
        )
      )
        return dialogError(
          "That sample username is already listed. Choose a different username.",
          "new-username",
        );
      accounts.push({
        id: String(++serial),
        display,
        username,
        group: "",
        session: "unchecked",
        balance: null,
        lastUse: null,
      });
      query = "";
      groupFilter = "all";
      pageNumber = 1;
      $("#account-search").value = "";
      log(`Added sample account ${display}.`);
      renderView();
      return true;
    },
  );
}
function manageGroups() {
  openDialog(
    "Groups",
    `<label for="new-group-name">New group name</label><input id="new-group-name" autocomplete="off" maxlength="80">${groups.size ? `<p class="muted">Existing groups: ${[...groups].sort().map(esc).join(", ")}.</p>` : `<p class="muted">No groups yet. Accounts can stay ungrouped.</p>`}`,
    "Add group",
    () => {
      const value = $("#new-group-name").value.trim();
      if (!value) return dialogError("Enter a group name.", "new-group-name");
      if (groups.has(value))
        return dialogError(
          "A group with that name already exists.",
          "new-group-name",
        );
      groups.add(value);
      renderGroups();
      log(`Added sample group ${value}.`);
      return true;
    },
  );
}
function perform(action, id) {
  $(".utility-menu").open = false;
  if (action === "edit") return editAccount(id);
  if (action === "edit-selected" && selected.size === 1)
    return editAccount([...selected][0]);
  if (action === "session") {
    const a = accounts.find((a) => a.id === id);
    return openDialog(
      "Sign-in required",
      `<p>The sample session for <strong>${esc(a.display)}</strong> has expired.</p><p>In Orbit, this would open its sign-in window. Here, you can mark the sample session as ready.</p>`,
      "Mark sample ready",
      () => {
        a.session = "ready";
        renderAccounts();
        log(`Marked the sample session for ${a.display} ready.`);
        return true;
      },
    );
  }
  if (action === "move") {
    return openDialog(
      "Move selected accounts",
      `<p>${selected.size} selected account${selected.size === 1 ? "" : "s"}.</p><label for="move-group">Group</label><select id="move-group"><option value="">No group</option>${[
        ...groups,
      ]
        .sort()
        .map((g) => `<option>${esc(g)}</option>`)
        .join("")}</select>`,
      "Move accounts",
      () => {
        const value = $("#move-group").value;
        accounts.forEach((a) => {
          if (selected.has(a.id)) a.group = value;
        });
        log(
          `Moved ${selected.size} sample accounts to ${value || "No group"}.`,
        );
        renderAccounts();
        return true;
      },
    );
  }
  if (action === "remove") {
    return openDialog(
      "Remove sample accounts?",
      `<p>Remove ${selected.size} selected sample account${selected.size === 1 ? "" : "s"} from this preview? You can undo the removal.</p><p>No real Orbit accounts will be changed.</p>`,
      "Remove sample accounts",
      () => {
        removed = accounts.filter((a) => selected.has(a.id));
        accounts = accounts.filter((a) => !selected.has(a.id));
        selected.clear();
        $("#undo").hidden = false;
        log(
          `Removed ${removed.length} sample accounts. Undo is available below.`,
        );
        renderView();
        return true;
      },
    );
  }
  if (action === "import") {
    return openDialog(
      "Import example accounts",
      `<p>Add three fictional accounts to try a partial import.</p><ul><li>Clay / clay_river</li><li>Juniper / juniper_evening</li><li>West / west_window</li></ul><p class="muted">No CSV or real credentials are read by this prototype.</p>`,
      "Import 3 examples",
      () => {
        let added = 0;
        [
          ["Clay", "clay_river"],
          ["Juniper", "juniper_evening"],
          ["West", "west_window"],
        ].forEach(([display, username]) => {
          if (!accounts.some((a) => a.username === username)) {
            accounts.push({
              id: String(++serial),
              display,
              username,
              group: "",
              session: "unchecked",
              balance: null,
              lastUse: null,
            });
            added++;
          }
        });
        log(`Imported ${added} sample accounts. Existing usernames were kept.`);
        renderView();
        return true;
      },
    );
  }
  if (action === "export") {
    const blob = new Blob(
      [JSON.stringify({ prototype: true, accounts }, null, 2)],
      { type: "application/json" },
    );
    const url = URL.createObjectURL(blob),
      link = document.createElement("a");
    link.href = url;
    link.download = "orbit-sample-accounts.json";
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    return log(
      "Exported sample data. No passwords or real account sessions are included.",
    );
  }
  if (action === "refresh") {
    if (scenario === "offline") {
      $("#offline-message").hidden = false;
      return feedback(
        "Sample session checks paused in the offline preview. Choose Mixed accounts to continue.",
      );
    }
    accounts.forEach((a) => {
      if ((!selected.size || selected.has(a.id)) && a.session === "unchecked")
        a.session = "ready";
    });
    renderAccounts();
    return log(
      "Sample session check finished. Expired samples still need attention.",
    );
  }
  if (action === "clear-activity") {
    activity = [];
    renderActivity();
    feedback("Prototype activity cleared.");
  }
  if (action === "go-accounts") go("accounts");
}
function fieldError(id, text) {
  const field = $(`#${id}`),
    node = $(
      `#${id === "place-id" ? "place" : id === "user-id" ? "user" : id === "server-code" ? "server" : "delay"}-error`,
    );
  field.setAttribute("aria-invalid", text ? "true" : "false");
  node.textContent = text;
  node.hidden = !text;
}
function launchProblems() {
  const errors = [];
  if (!selected.size)
    errors.push(["table-scroll", "Select at least one account in the table."]);
  const mode = $("#launch-mode").value;
  const place =
    $("#experience").value === "custom"
      ? $("#place-id").value.trim()
      : $("#experience").value;
  if (
    mode !== "follow" &&
    $("#experience").value === "custom" &&
    !/^[1-9]\d*$/.test(place)
  )
    errors.push([
      "place-id",
      "Enter a place ID using digits greater than zero.",
    ]);
  if (mode === "follow" && !/^[1-9]\d*$/.test($("#user-id").value.trim()))
    errors.push([
      "user-id",
      "Enter the user ID to follow, using digits greater than zero.",
    ]);
  if (mode === "private" && !$("#server-code").value.trim())
    errors.push(["server-code", "Enter a private server code."]);
  const delay = Number($("#launch-delay").value);
  if (!Number.isInteger(delay) || delay < 1 || delay > 60)
    errors.push([
      "launch-delay",
      "Use a launch delay between 1 and 60 seconds.",
    ]);
  const expired = accounts.filter(
    (a) => selected.has(a.id) && a.session === "expired",
  );
  if (expired.length)
    errors.push([
      "table-scroll",
      `${expired.length} selected account${expired.length === 1 ? " needs" : "s need"} sign-in. Open the session message in the table.`,
    ]);
  if (scenario === "offline")
    errors.push([
      "scenario",
      "The preview is offline. Choose another preview state before launching.",
    ]);
  return errors;
}
function showLaunchErrors(errors, focus = false) {
  ["place-id", "user-id", "server-code", "launch-delay"].forEach((id) =>
    fieldError(id, errors.find((e) => e[0] === id)?.[1] || ""),
  );
  const box = $("#launch-errors");
  box.hidden = !errors.length;
  box.innerHTML = errors.length
    ? `<strong>Before launching</strong><ul>${errors.map(([id, text]) => `<li><a href="#${id}">${esc(text)}</a></li>`).join("")}</ul>`
    : "";
  if (
    errors.some((e) =>
      ["user-id", "server-code", "launch-delay"].includes(e[0]),
    )
  )
    $("#launch-options").open = true;
  if (focus && errors.length) box.focus();
}
function updateLaunchFields() {
  $("#custom-place-field").hidden =
    $("#experience").value !== "custom" || $("#launch-mode").value === "follow";
  $("#follow-field").hidden = $("#launch-mode").value !== "follow";
  $("#server-field").hidden = $("#launch-mode").value === "follow";
  $("#server-field label").innerHTML =
    $("#launch-mode").value === "private"
      ? "Private server code"
      : 'Server code <span class="optional">(optional)</span>';
  renderSelection();
}
function simulateLaunch() {
  const problems = launchProblems();
  showLaunchErrors(problems, true);
  if (problems.length) return;
  const queue = [...selected],
    token = ++queueToken;
  let index = 0;
  queueRunning = true;
  renderSelection();
  log(
    `Demo queue started for ${queue.length} account${queue.length === 1 ? "" : "s"}. No Roblox clients will open.`,
  );
  function next() {
    if (token !== queueToken) return;
    if (index === queue.length) {
      queueRunning = false;
      renderSelection();
      log(
        `Simulated launch finished for ${queue.length} account${queue.length === 1 ? "" : "s"}.`,
      );
      return;
    }
    const account = accounts.find((a) => a.id === queue[index]);
    if (!account) {
      index++;
      next();
      return;
    }
    account.session = "launching";
    renderAccounts();
    feedback(
      `Demo launch ${index + 1} of ${queue.length}: ${account.display}.`,
    );
    setTimeout(() => {
      if (token !== queueToken) return;
      account.session = "running";
      account.lastUse = Date.now();
      index++;
      renderAccounts();
      next();
    }, 650);
  }
  next();
}
function cancelQueue() {
  queueToken++;
  queueRunning = false;
  accounts.forEach((a) => {
    if (a.session === "launching") a.session = "unchecked";
  });
  renderAccounts();
  log("Demo launch queue cancelled. Completed sample launches were kept.");
}
function setScenario(next) {
  queueToken++;
  queueRunning = false;
  scenario = next;
  accounts =
    next === "empty" || next === "loading"
      ? []
      : makeAccounts(next === "large" ? 5000 : seed.length);
  if (next === "expired")
    accounts.forEach((a) => {
      a.session = "expired";
    });
  groups = new Set(accounts.map((a) => a.group).filter(Boolean));
  selected.clear();
  removed = null;
  $("#undo").hidden = true;
  pageNumber = 1;
  query = "";
  groupFilter = "all";
  $("#account-search").value = "";
  showLaunchErrors([]);
  renderView();
  feedback(
    next === "loading"
      ? "Loading preview held for inspection. Choose another state to continue."
      : "Sample preview changed. No real accounts were changed.",
  );
}
function applyTheme() {
  const choice = $("#theme").value;
  document.documentElement.dataset.theme =
    choice === "system"
      ? matchMedia("(prefers-color-scheme: dark)").matches
        ? "blue"
        : "light"
      : choice;
  document.documentElement.dataset.density = $("#density").value;
  try {
    localStorage.setItem(
      "orbit-design-prototype-preferences",
      JSON.stringify({ theme: choice, density: $("#density").value }),
    );
  } catch {}
}
document.addEventListener("click", (event) => {
  const nav = event.target.closest("[data-view]");
  if (nav) {
    event.preventDefault();
    go(nav.dataset.view);
    return;
  }
  const group = event.target.closest("[data-group]");
  if (group) {
    groupFilter = group.dataset.group;
    pageNumber = 1;
    go("accounts");
    return;
  }
  const action = event.target.closest("[data-action]");
  if (action) perform(action.dataset.action, action.dataset.id);
  const place = event.target.closest("[data-place]");
  if (place) {
    $("#experience").value = place.dataset.place;
    $("#launch-mode").value = "game";
    updateLaunchFields();
    go("accounts");
    feedback("Sample experience selected. Choose accounts to launch.");
    $("#experience").focus();
  }
  const errorLink = event.target.closest("#launch-errors a");
  if (errorLink) {
    event.preventDefault();
    $(errorLink.getAttribute("href"))?.focus();
  }
});
document.addEventListener("change", (event) => {
  if (event.target.dataset.select) {
    event.target.checked
      ? selected.add(event.target.dataset.select)
      : selected.delete(event.target.dataset.select);
    renderAccounts();
  }
});
$("#select-page").addEventListener("change", (event) => {
  currentRows().forEach((a) => {
    event.target.checked ? selected.add(a.id) : selected.delete(a.id);
  });
  renderAccounts();
});
$("#account-search").addEventListener("input", (event) => {
  query = event.target.value;
  pageNumber = 1;
  renderAccounts();
});
$("#account-sort").addEventListener("change", (event) => {
  sort = event.target.value;
  pageNumber = 1;
  renderAccounts();
});
$("#previous-page").addEventListener("click", () => {
  pageNumber--;
  renderAccounts();
  $("#table-scroll").scrollTop = 0;
});
$("#next-page").addEventListener("click", () => {
  pageNumber++;
  renderAccounts();
  $("#table-scroll").scrollTop = 0;
});
$("#empty-action").addEventListener("click", () => {
  if (!accounts.length) addAccount();
  else {
    query = "";
    groupFilter = "all";
    pageNumber = 1;
    $("#account-search").value = "";
    renderAccounts();
    $("#account-search").focus();
  }
});
$("#add-account").addEventListener("click", addAccount);
$("#new-group").addEventListener("click", manageGroups);
$("#dialog-form").addEventListener("submit", (event) => {
  event.preventDefault();
  if (dialogAction?.()) closeDialog();
});
$("#close-dialog").addEventListener("click", closeDialog);
$("#cancel-dialog").addEventListener("click", closeDialog);
$("#dialog").addEventListener("close", () => {
  const replacement = lastTrigger?.dataset.id
    ? document.querySelector(
        `[data-action="${lastTrigger.dataset.action}"][data-id="${lastTrigger.dataset.id}"]`,
      )
    : null;
  const target =
    lastTrigger?.isConnected && lastTrigger.getClientRects().length
      ? lastTrigger
      : replacement || $("#add-account");
  target?.focus();
});
$("#dialog-content").addEventListener("input", (event) => {
  if (event.target.getAttribute("aria-invalid") === "true") {
    event.target.removeAttribute("aria-invalid");
    $("#dialog-error").hidden = true;
  }
});
$("#launch-form").addEventListener("submit", (event) => {
  event.preventDefault();
  if (!queueRunning) simulateLaunch();
});
$("#launch-form").addEventListener("input", (event) => {
  renderSelection();
  if (event.target.getAttribute("aria-invalid") === "true")
    showLaunchErrors(launchProblems());
});
$("#launch-form").addEventListener("change", () => {
  updateLaunchFields();
  if (!$("#launch-errors").hidden) showLaunchErrors(launchProblems());
});
$("#launch-form").addEventListener("focusout", (event) => {
  if (
    ["place-id", "user-id", "server-code", "launch-delay"].includes(
      event.target.id,
    )
  ) {
    const error = launchProblems().find((e) => e[0] === event.target.id);
    fieldError(event.target.id, error?.[1] || "");
  }
});
$("#cancel-launch").addEventListener("click", cancelQueue);
$("#undo").addEventListener("click", () => {
  if (!removed) return;
  accounts.push(...removed);
  log(`Restored ${removed.length} sample accounts.`);
  removed = null;
  $("#undo").hidden = true;
  renderView();
});
$("#scenario").addEventListener("change", (event) =>
  setScenario(event.target.value),
);
$("#theme").addEventListener("change", applyTheme);
$("#density").addEventListener("change", applyTheme);
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if ($("#theme").value === "system") applyTheme();
});
window.addEventListener("popstate", () => {
  readLocation();
  renderView();
});
try {
  const prefs = JSON.parse(
    localStorage.getItem("orbit-design-prototype-preferences") || "null",
  );
  if (prefs) {
    if (["blue", "violet", "light", "system"].includes(prefs.theme))
      $("#theme").value = prefs.theme;
    if (["comfortable", "compact"].includes(prefs.density))
      $("#density").value = prefs.density;
  }
} catch {}
readLocation();
applyTheme();
updateLaunchFields();
renderView();

document.addEventListener("keydown", (event) => {
  const menu = $(".utility-menu");
  if (event.key === "Escape" && menu.open && !$("#dialog").open) {
    menu.open = false;
    $(".utility-menu summary").focus();
  }
});
