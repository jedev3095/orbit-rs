(() => {
  const listeners = [];
  const names = ["Marlow", "Northstar", "Cedar", "Harbor", "Anneliese Vandenberghe-Okonkwo", "Kestrel", "Ito", "Brindle"];
  const groups = ["Main", "Trading", "Archive"];
  const statuses = ["Unchecked", "Online", "Unchecked", "Needs login", "Unchecked", "Unchecked", "In game"];
  const fixture = {
    accounts: Array.from({ length: 36 }, (_, i) => {
      const status = statuses[i % statuses.length];
      return {
        id: `00000000-0000-4000-8000-${String(i + 1).padStart(12, "0")}`,
        userId: 50000 + i * 7,
        username: i === 4 ? "anneliese_vandenberghe_okonkwo_2019" : `${names[i % names.length].toLowerCase().split(" ")[0]}_${String(i).padStart(2, "0")}`,
        displayName: `${names[i % names.length]} ${String(i).padStart(2, "0")}`,
        alias: i % 9 === 0 ? "alt" : "",
        description: "",
        fields: {},
        group: i % 5 === 3 ? "" : groups[i % groups.length],
        status,
        running: status === "In game",
        connected: false,
        lastError: status === "Needs login" ? "Session expired. Refresh the sign-in or add the account again." : "",
        robux: i % 3 === 0 ? [0, 68, 1284, 15, 240000][i % 5] : null,
        lastUse: i % 4 === 1 ? Date.now() - i * 3600e3 * 5 : null,
        placeId: 0, jobId: "", autoRelaunch: false, relaunchSeconds: 60,
      };
    }),
    groups: ["Main", "Trading", "Archive"],
    games: [
      { placeId: 189707, name: "Saved experience", creator: "Example studio", favorite: true, image: "", players: 123 },
      { placeId: 4924922222, name: "Brookhaven-style hangout", creator: "Sample group", favorite: false, image: "", players: 48210 },
    ],
    settings: { launchDelay: 8, multiInstance: true, hideUsernames: false, rememberWindows: true, closePrevious: false, apiEnabled: false, apiPort: 17963, accent: "blue" },
    activity: [
      { time: Date.now() - 3600e3, level: "info", message: "Prototype started with sample data." },
    ],
    demo: true, version: "prototype", apiRunning: false, apiPort: 17963,
    passwords: { count: 4, available: true },
    sessionRefresh: { running: false, total: 0 },
    backups: { enabled: false },
    launching: false,
  };
  const push = () => listeners.forEach((l) => l({ data: { type: "state", data: structuredClone(fixture) } }));
  const log = (message, level = "info") => fixture.activity.unshift({ time: Date.now(), level, message });
  const find = (id) => fixture.accounts.find((a) => a.id === id);
  const later = (ms, work) => setTimeout(() => { work(); push(); }, ms);
  const handlers = {
    state: () => structuredClone(fixture),
    createGroup: ({ name }) => {
      if (!name?.trim()) throw Error("Use a group name between 1 and 80 characters.");
      if (fixture.groups.includes(name.trim())) throw Error("A group with that name already exists.");
      fixture.groups.push(name.trim());
    },
    renameGroup: ({ oldName, name }) => {
      if (name !== oldName && fixture.groups.includes(name)) throw Error("A group with that name already exists.");
      fixture.groups = fixture.groups.map((g) => (g === oldName ? name : g));
      fixture.accounts.forEach((a) => { if (a.group === oldName) a.group = name; });
    },
    deleteGroup: ({ name }) => {
      fixture.groups = fixture.groups.filter((g) => g !== name);
      fixture.accounts.forEach((a) => { if (a.group === name) a.group = ""; });
    },
    setGroup: ({ ids, name }) => fixture.accounts.forEach((a) => { if (ids.includes(a.id)) a.group = name; }),
    editAccount: (p) => Object.assign(find(p.id), { alias: p.alias, group: p.group, description: p.description }),
    remove: ({ ids }) => { fixture.accounts = fixture.accounts.filter((a) => !ids.includes(a.id)); log(`Removed ${ids.length} account(s) from the vault.`); },
    stop: ({ ids }) => { ids.forEach((id) => Object.assign(find(id), { running: false, status: "Unchecked" })); },
    refresh: ({ ids }) => {
      ids.forEach((id) => { const a = find(id); if (a.status === "Unchecked") a.status = "Checking"; });
      later(1200, () => ids.forEach((id) => { const a = find(id); if (a.status === "Checking") a.status = "Online"; }));
    },
    refreshExpired: () => {
      const expired = fixture.accounts.filter((a) => a.status === "Needs login");
      fixture.sessionRefresh = { running: true, total: expired.length, done: 0, current: expired[0]?.displayName || "" };
      later(1800, () => {
        expired.forEach((a) => Object.assign(a, { status: "Online", lastError: "" }));
        fixture.sessionRefresh = { running: false, total: 0 };
      });
    },
    launch: ({ ids }) => {
      let failed = 0;
      ids.forEach((id, n) => {
        const a = find(id);
        if (a.status === "Needs login") { failed++; a.lastError = "Session expired. Refresh the sign-in or add the account again."; return; }
        a.status = "Launching"; a.running = true;
        later(900 * (n + 1), () => { a.status = "In game"; });
      });
      log(`Launch requested for ${ids.length} account(s). Nothing is actually started in this prototype.`);
      return { failed, launched: ids.length - failed };
    },
    settings: (p) => { Object.assign(fixture.settings, p); },
    addGame: (p) => { fixture.games.unshift({ placeId: Number(p.placeId), name: p.name || `Place ${p.placeId}`, creator: "Sample", favorite: false, image: "", players: 0 }); },
    favorite: ({ placeId }) => { const g = fixture.games.find((x) => x.placeId === placeId); if (g) g.favorite = !g.favorite; },
    removeGame: ({ placeId }) => { fixture.games = fixture.games.filter((g) => g.placeId !== placeId); },
    export: () => { log("Export requested (sample only, no file written)."); },
    import: () => { log("Import requested (sample only, nothing imported)."); },
    browser: () => { log("Account browser requested (sample only)."); },
  };
  window.__bridge = {
    addEventListener: (_, l) => listeners.push(l),
    postMessage(message) {
      let error = "", data = null;
      try { data = handlers[message.action]?.(message.payload || {}) ?? null; } catch (e) { error = e.message; }
      if (message.action !== "state" && !error) queueMicrotask(push);
      setTimeout(() => listeners.forEach((l) => l({ data: { type: "result", id: message.id, ok: !error, error, data } })), 120);
    },
  };
  addEventListener("DOMContentLoaded", () => {
    const dlg = document.getElementById("notes");
    document.getElementById("notes-open").addEventListener("click", () => dlg.showModal());
    dlg.querySelector("button").addEventListener("click", () => dlg.close());
  });
})();
