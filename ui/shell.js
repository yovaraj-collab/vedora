"use strict";

/*
 * Vedora's shell: the lists, the bars and the frame a document is drawn in.
 *
 * It asks Rust for everything by `call` and never sees what is in a file. The document's page is
 * on another origin, and the two talk over one message channel in short fixed words, read in
 * `heard`: whatever a document manages to say there, it can only ever be one of those.
 */

const $ = (id) => document.getElementById(id);
const { invoke } = window.__TAURI__.core;

let shelf = { recents: [], folders: [], settings: { theme: "system", night: false, remember: true, offer: true }, platform: "" };
const phone = () => shelf.platform === "android";

/* ---------------------------------------------------------------- asking Rust */

let waiting = 0;
async function call(command, args) {
  waiting++;
  const slow = setTimeout(() => { $("busy").hidden = false; }, 250);
  try {
    return await invoke(command, args);
  } finally {
    clearTimeout(slow);
    if (!--waiting) $("busy").hidden = true;
  }
}

const words = (e) => (e && e.message) || String(e);

function attempt(work) {
  return async (...args) => {
    try { return await work(...args); } catch (e) { say(words(e)); }
  };
}

/* ---------------------------------------------------------------- small pieces */

function make(tag, props = {}, ...children) {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...children.filter((c) => c != null));
  return el;
}

let toastTimer = 0;
function say(text, label, act) {
  const toast = $("toast");
  toast.replaceChildren(make("span", { textContent: text }));
  if (label) toast.append(make("button", { textContent: label, onclick: () => { toast.hidden = true; act(); } }));
  toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { toast.hidden = true; }, label ? 7000 : 4500);
}

/* A question over everything. Resolves to what `buttons` give for the one pressed, or null. */
function ask({ title, body = [], buttons, wide }) {
  const box = $("ask");
  return new Promise((done) => {
    const finish = (answer) => { box.onclose = null; if (box.open) box.close(); done(answer); };
    const form = make("form", { method: "dialog" });
    if (title) form.append(make("h3", { textContent: title }));
    form.append(...body);
    const row = make("div", { className: "buttons" });
    for (const [text, value, go] of buttons) {
      row.append(make("button", {
        textContent: text, type: go ? "submit" : "button", className: go ? "go" : "",
        onclick: go ? null : () => finish(typeof value === "function" ? value() : value),
      }));
    }
    const main = buttons.find((b) => b[2]);
    form.onsubmit = (e) => { e.preventDefault(); if (main) finish(typeof main[1] === "function" ? main[1]() : main[1]); };
    form.append(row);
    box.replaceChildren(form);
    box.style.width = wide ? "min(520px, calc(100vw - 32px))" : "";
    box.onclose = () => finish(null);
    if (box.open) box.close();
    box.showModal();
    const input = form.querySelector("input:not([type=checkbox])");
    if (input) input.focus();
  });
}

async function askPassword(wrong) {
  const input = make("input", { type: "password", autocomplete: "off" });
  input.setAttribute("aria-label", "Password");
  return ask({
    title: "This archive is locked",
    body: [make("p", { textContent: wrong ? "That password did not work. Try again." : "Enter its password to open it." }), input],
    buttons: [["Cancel", null], ["Open", () => input.value, true]],
  });
}

/* Runs `work(password)` and asks for a password for as long as that is what is missing */
async function unlocked(work, known) {
  let password = known;
  for (;;) {
    try { return { got: await work(password), password }; } catch (e) {
      if (e.code !== "password" && e.code !== "password-wrong") throw e;
      password = await askPassword(e.code === "password-wrong" && password !== known);
      if (!password) return null;
    }
  }
}

function size(bytes) {
  if (!bytes) return "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const n = Math.min(4, Math.floor(Math.log(bytes) / Math.log(1024)));
  const v = bytes / 1024 ** n;
  return `${v >= 10 || !n ? Math.round(v) : v.toFixed(1)} ${units[n]}`;
}

function when(ms) {
  if (!ms) return "";
  const days = Math.floor((new Date().setHours(0, 0, 0, 0) - new Date(ms).setHours(0, 0, 0, 0)) / 864e5);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  return new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
}

const LOOKS = {
  pdf: ["#d5383f"], docx: ["#2a62c9"], prose: ["#3c78d8"], xlsx: ["#1c8a57"], pptx: ["#d0612b"], md: ["#33475f"],
  html: ["#7a4fd0"], text: ["#5b6f8a"], epub: ["#0f9aa8", "book"], image: ["#8a49c2", "picture"], raster: ["#8a49c2", "picture"],
  video: ["#c13a78", "video"], audio: ["#c13a78", "audio"], model: ["#0a7f9c", "model"], drawing: ["#0a7f9c", "drawing"],
  comic: ["#b8720c", "book"], archive: ["#94702a", "archive"], unsupported: ["#7f8fa5", "file"], folder: ["#1263f1", "folder"],
};

function badge(kind, name) {
  const [colour, picture] = LOOKS[kind] || LOOKS.unsupported;
  const el = make("span", { className: "badge" });
  el.setAttribute("aria-hidden", "true");
  el.style.setProperty("--b", colour);
  const ext = /\.([a-z0-9]{1,4})$/i.exec(name);
  if (picture || !ext) el.append(icon(picture || "file"));
  else el.textContent = ext[1].toUpperCase();
  return el;
}

function row(item, detail, open, drop) {
  const li = make("li", {}, make("button", { className: "file", onclick: open },
    badge(item.folder ? "folder" : item.kind, item.name),
    make("div", {}, make("b", { textContent: item.name, title: item.name }), make("small", { textContent: detail }))));
  if (drop) {
    const x = make("button", { className: "drop", onclick: drop }, icon("close"));
    x.setAttribute("aria-label", `Remove ${item.name} from the list`);
    li.append(x);
  }
  return li;
}

const fold = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/* ---------------------------------------------------------------- where the reader is */

/*
 * A stack of what is on screen, mirrored one for one in the web view's history, so that Android's
 * Back, a mouse's back button and Escape all mean the same as the arrow in the bar.
 */
const stack = [{ screen: "home" }];
const top = () => stack[stack.length - 1];

function go(entry) {
  leave(top());
  stack.push(entry);
  history.pushState({ depth: stack.length }, "");
  show();
}

function back() {
  if (stack.length > 1) history.back();
}

addEventListener("popstate", () => {
  if ($("ask").open) { $("ask").close(); }
  if (stack.length < 2) return;
  const gone = stack.pop();
  leave(gone);
  // A folder inside an archive is still the archive, which closes with its first screen
  if (gone.doc && !gone.part) call("close", { id: gone.doc.id });
  show();
});

function show() {
  const at = top();
  hideMenu();
  for (const s of ["home", "browse", "reader"]) $(s).hidden = s !== at.screen;
  if (at.screen === "home") refreshHome();
  if (at.screen === "browse") drawBrowse(at);
  if (at.screen === "reader") drawReader(at);
  document.title = at.title ? `${at.title} - Vedora` : "Vedora";
}

function leave(entry) {
  if (entry.screen === "reader") closeFrame(entry);
  if (entry.screen === "browse") entry.scrolled = document.querySelector("#browse .shelf").scrollTop;
}

/* ---------------------------------------------------------------- home */

async function refreshHome() {
  shelf = await call("home");
  $("foldersPart").hidden = !shelf.folders.length;
  $("folders").replaceChildren(...shelf.folders.map((f) => {
    const drop = make("button", {
      className: "drop",
      onclick: attempt(async () => { await call("folder_remove", { path: f.path }); refreshHome(); }),
    }, icon("close"));
    drop.setAttribute("aria-label", `Remove ${f.name}`);
    return make("div", { className: "chip" },
      make("button", { onclick: () => openFolder(f) }, icon("folder"), make("span", { textContent: f.name })), drop);
  }));
  $("dropHint").hidden = phone();
  drawRecents();
}

function drawRecents() {
  const wanted = fold($("recentSearch").querySelector("input").value);
  const all = shelf.recents;
  $("empty").hidden = all.length > 0;
  $("clearBtn").hidden = !all.length;
  $("recentSearch").hidden = all.length < 8;
  $("recents").replaceChildren(...all.filter((r) => fold(r.name).includes(wanted)).map((r) =>
    row(r, [r.label, size(r.size), when(r.opened)].filter(Boolean).join(" · "), () => openPath(r.path),
      attempt(async () => { await call("recent_remove", { path: r.path }); refreshHome(); }))));
}

const openPath = attempt(async (path, among) => reveal(await call("open", { path }), among));

/* Puts an opened document on screen: a list for an archive, the reader for anything else */
function reveal(doc, among) {
  if (!doc) return;
  if (doc.kind === "archive") return openArchive(doc);
  go({ screen: "reader", doc, title: doc.name, among });
}

async function openArchive(doc, encoding) {
  const listed = await unlocked((password) => call("archive_list", { id: doc.id, encoding, password }));
  if (!listed) return void call("close", { id: doc.id });
  go({ screen: "browse", doc, title: doc.name, entries: listed.got, inside: "", password: listed.password, encoding });
}

const pickFile = attempt(async () => reveal(await call("pick_file")));

const addFolder = attempt(async () => {
  const folder = await call("pick_folder");
  if (folder) openFolder(folder);
});

/* ---------------------------------------------------------------- a folder, or an archive */

const openFolder = attempt(async (folder) => {
  const items = await call("folder_list", { path: folder.path });
  go({ screen: "browse", title: folder.name, items, folder });
});

/* What the archive's folder `inside` holds, its folders made up from the paths of its files */
function insideOf(entries, inside) {
  const folders = new Map();
  const files = [];
  for (const e of entries) {
    if (!e.path.startsWith(inside)) continue;
    const rest = e.path.slice(inside.length);
    const cut = rest.indexOf("/");
    if (cut < 0) files.push({ ...e, name: rest });
    else {
      const name = rest.slice(0, cut);
      folders.set(name, (folders.get(name) || 0) + 1);
    }
  }
  const byName = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
  return [...[...folders].map(([name, count]) => ({ name, folder: true, count })), ...files]
    .sort((a, b) => !!b.folder - !!a.folder || byName.compare(a.name, b.name));
}

const SORTS = {
  name: () => 0,
  modified: (a, b) => (b.modified || 0) - (a.modified || 0),
  size: (a, b) => b.size - a.size,
  kind: (a, b) => a.kind.localeCompare(b.kind),
};

function drawBrowse(at) {
  $("browseTitle").textContent = at.title;
  $("browsePath").textContent = at.doc ? [at.archive || (at.inside ? at.doc.name : ""), "Archive"].filter(Boolean).join(" · ") : "Folder";
  $("encodingBtn").hidden = !at.doc || at.inside !== "";
  $("browseSearch").value = at.wanted || "";
  $("sort").value = at.sort || "name";
  drawItems();
  document.querySelector("#browse .shelf").scrollTop = at.scrolled || 0;
}

function shownItems(at) {
  const all = at.doc ? insideOf(at.entries, at.inside) : at.items;
  const wanted = fold(at.wanted || "");
  const sort = SORTS[at.sort || "name"];
  // A stable sort, over what already comes by name
  return all.filter((i) => fold(i.name).includes(wanted)).sort((a, b) => !!b.folder - !!a.folder || (a.folder ? 0 : sort(a, b)));
}

function drawItems() {
  const at = top();
  const items = shownItems(at);
  const files = items.filter((i) => !i.folder && i.kind !== "archive");
  $("itemsEmpty").hidden = items.length > 0;
  $("items").replaceChildren(...items.slice(0, 3000).map((i) => {
    if (i.folder && at.doc) {
      const detail = i.count === 1 ? "1 file" : `${i.count} files`;
      return row(i, detail, () => go({ ...at, title: i.name, inside: `${at.inside}${i.name}/`, wanted: "", scrolled: 0, part: true, archive: at.doc.name }));
    }
    if (i.folder) return row(i, "Folder", () => openFolder(i));
    const detail = [size(i.size), when(i.modified), i.encrypted ? "Locked" : ""].filter(Boolean).join(" · ");
    // An archive opens as a list of its own, which Next and Previous do not step through
    const among = i.kind === "archive" ? { files: [i], at: 0, from: at } : { files, at: files.indexOf(i), from: at };
    return row(i, detail, () => openAmong(among));
  }));
}

/* Opens one of a list's files, which Next and Previous then step through */
const openAmong = attempt(async (among, replacing) => {
  const file = among.files[among.at];
  if (!file) return;
  const from = among.from;
  let doc;
  if (from.doc) {
    const opened = await unlocked((password) =>
      call("open_entry", { id: from.doc.id, index: file.index, name: file.path, password }), from.password);
    if (!opened) return;
    from.password = opened.password;
    doc = opened.got;
  } else doc = await call("open", { path: file.path });
  if (!replacing) return reveal(doc, among);
  // A step changes the document in place, so Back still leads to the list
  const old = top();
  leave(old);
  call("close", { id: old.doc.id });
  stack[stack.length - 1] = { screen: "reader", doc, title: doc.name, among };
  show();
});

function step(by) {
  const { among } = top();
  if (!among || !among.files[among.at + by]) return;
  openAmong({ ...among, at: among.at + by }, true);
}

const NAMES = [["", "Detect"], ["utf-8", "Unicode (UTF-8)"], ["gbk", "Chinese, simplified"], ["big5", "Chinese, traditional"],
  ["shift_jis", "Japanese"], ["euc-kr", "Korean"], ["ibm866", "Russian (DOS)"], ["windows-1251", "Cyrillic (Windows)"],
  ["windows-1252", "Western European"], ["windows-1256", "Arabic"], ["windows-874", "Thai"], ["windows-1258", "Vietnamese"]];

const chooseEncoding = attempt(async () => {
  const at = top();
  const pick = make("select", {}, ...NAMES.map(([value, textContent]) => make("option", { value, textContent })));
  pick.value = at.encoding || "";
  pick.style.cssText = "width:100%;margin-bottom:16px";
  const label = await ask({
    title: "File name encoding",
    body: [make("p", { textContent: "If the names in this archive look wrong, choose the language they were written in." }), pick],
    buttons: [["Cancel", null], ["Use", () => pick.value, true]],
  });
  if (label === null) return;
  at.encoding = label;
  at.entries = await call("archive_list", { id: at.doc.id, encoding: label || null, password: at.password || null });
  drawItems();
});

/* ---------------------------------------------------------------- the reader */

/* The scheme's address, which Windows and Android spell as a website's */
const VIEWER = /Windows|Android/.test(navigator.userAgent) ? "https://vedora.localhost" : "vedora://localhost";

const FINDS = ["pdf", "docx", "prose", "xlsx", "pptx", "md", "html", "text", "epub"];
const NIGHTS = ["pdf", "docx", "prose", "xlsx"];
const PRINTS = ["pdf", "docx", "prose", "pptx", "md", "html", "text", "image", "raster"];
const STEPLESS = ["video", "audio", "model", "drawing", "unsupported"];
const RANGED = 16 * 1024 * 1024;

let port = null;

function drawReader(at) {
  const { doc } = at;
  const asText = at.asText;
  at.kind = asText ? "text" : doc.kind;
  $("docTitle").textContent = doc.name;
  $("docInfo").textContent = [asText ? "Shown as text" : doc.label, size(doc.size)].filter(Boolean).join(" · ");
  at.night = NIGHTS.includes(at.kind) && shelf.settings.night;
  at.failed = false;
  at.page = at.pages = 0;
  at.entries = null;
  $("contents").hidden = true;
  closeFind();
  drawTools(at);

  const q = new URLSearchParams({ doc: doc.id, name: doc.name, ext: doc.ext, kind: doc.kind, length: doc.size });
  if (at.night) q.set("night", "1");
  if (doc.kind === "pdf" && doc.size >= RANGED) q.set("ranged", "1");
  const place = at.at ?? doc.at;
  if (!asText && /^p\d+$/.test(place)) q.set("resume", place.slice(1));
  if (!asText && /^\d+\.\d+$/.test(place)) q.set("at", place);

  // A new frame each time, since changing one's address would add a step to Back
  const frame = make("iframe", { title: doc.name });
  frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-modals");
  frame.src = `${VIEWER}/viewer/${asText ? "text.html" : doc.page}?${q}`;
  frame.onload = () => {
    const channel = new MessageChannel();
    port = channel.port1;
    const mine = port;
    port.onmessage = (e) => { if (port === mine && top() === at) heard(at, String(e.data)); };
    // Its origin is written "null" by some engines, and only this frame can receive it
    frame.contentWindow.postMessage("vw-search-port", "*", [channel.port2]);
    frame.focus();
  };
  $("frame").replaceChildren(frame);
  wake();
}

function closeFrame(at) {
  keepPlace(at);
  if (port) port.close();
  port = null;
  $("frame").replaceChildren();
}

const tell = (msg) => { if (port) port.postMessage(msg); };

function drawTools(at) {
  const ok = !at.failed;
  $("contentsBtn").hidden = !ok || !at.entries;
  $("findBtn").hidden = !ok || !FINDS.includes(at.kind);
  $("nightBtn").hidden = !ok || !NIGHTS.includes(at.kind);
  $("nightBtn").setAttribute("aria-pressed", String(!!at.night));
  $("turnBtn").hidden = !ok || !["image", "raster"].includes(at.kind);
  $("zoomPart").hidden = !ok || STEPLESS.includes(at.kind);
  $("pageBtn").hidden = !ok || !at.pages;
  $("pageBtn").textContent = at.pages ? `${at.page} / ${at.pages}` : "";
  const { among } = at;
  $("prevFile").hidden = $("nextFile").hidden = !among || among.files.length < 2;
  if (among) {
    $("prevFile").disabled = among.at === 0;
    $("nextFile").disabled = among.at === among.files.length - 1;
  }
  $("dock").hidden = [...$("dock").children].every((c) => c.hidden);
}

/* One word from the document's page. Anything not exactly one of these is dropped. */
function heard(at, msg) {
  let m;
  if ((m = /^page (\d{1,7}) (\d{1,7})$/.exec(msg))) {
    at.page = Number(m[1]);
    at.pages = Number(m[2]);
    at.place = at.page > 1 && at.page < at.pages ? `p${at.page}` : "";
    at.percent = Math.round((at.page / at.pages) * 100);
    drawTools(at);
    markContents(at);
    wake();
  } else if ((m = /^at (\d{1,12}) (\d{1,12})$/.exec(msg))) {
    at.place = m[1] === "0" && m[2] === "0" ? "" : `${m[1]}.${m[2]}`;
    keepSoon(at);
  } else if ((m = /^(\d{1,9}) (\d{1,9}) ([01])$/.exec(msg))) {
    at.found = Number(m[2]);
    $("findCount").textContent = $("findBox").value
      ? at.found ? `${m[1]} of ${m[2]}` : m[3] === "1" ? "No matches" : "Searching…" : "";
  } else if ((m = /^zoom (\d{1,5})$/.exec(msg))) {
    $("zoomNow").textContent = `${m[1]}%`;
    wake();
  } else if ((m = /^key (\S{1,12})$/.exec(msg))) {
    pressed(m[1]);
  } else if (msg.startsWith("contents\n")) {
    at.entries = msg.split("\n").slice(1, 5001).map((line) => /^(\d{1,3}) (\d{1,7}) (\S+) (\S+) (.+)$/.exec(line))
      .map((e) => e && { depth: Math.min(8, Number(e[1])), place: Number(e[2]), dir: e[3], title: e[5].slice(0, 300) });
    drawContents(at);
    drawTools(at);
  } else if (msg.startsWith("link ") && /^link (https?|mailto|tel):/i.test(msg)) {
    offerLink(msg.slice(5, 4000));
  } else if (msg === "failed") {
    at.failed = true;
    drawTools(at);
  } else if (msg === "elsewhere") {
    elsewhere();
  }
  if (msg.startsWith("page ")) keepSoon(at);
}

let keepTimer = 0;
function keepSoon(at) {
  clearTimeout(keepTimer);
  keepTimer = setTimeout(() => keepPlace(at), 1500);
}
function keepPlace(at) {
  clearTimeout(keepTimer);
  if (at.place === undefined || at.place === at.kept || at.asText) return;
  at.kept = at.place;
  at.at = at.place;
  invoke("place_save", { key: at.doc.key, at: at.place, percent: at.percent || 0 }).catch(() => {});
}
document.addEventListener("visibilitychange", () => {
  if (document.hidden && top().screen === "reader") keepPlace(top());
  if (!document.hidden) takeIncoming();
});

const offerLink = attempt(async (url) => {
  const yes = await ask({
    title: "Open this link?", body: [make("p", { className: "said", textContent: url })],
    buttons: [["Cancel", null], ["Open", true, true]],
  });
  if (yes) await call("follow_link", { url });
});

/* The dock rests on a phone's narrow screen, out of the way of the words, until it has news */
let dockTimer = 0;
function wake() {
  const dock = $("dock");
  dock.classList.remove("rest");
  clearTimeout(dockTimer);
  dockTimer = setTimeout(() => dock.classList.add("rest"), 3500);
}
$("reader").addEventListener("pointermove", wake);
$("dock").addEventListener("pointerdown", wake);

/* Contents */
function drawContents(at) {
  document.querySelector("#contents ol").replaceChildren(...at.entries.map((e, i) => {
    if (!e) return make("li", { hidden: true });
    const b = make("button", {
      dir: e.dir === "rtl" || e.dir === "ltr" ? e.dir : "auto", disabled: !e.place,
      onclick: () => { tell(`e${i}`); if (innerWidth <= 760) $("contents").hidden = true; },
    }, make("span", { textContent: e.title }), at.pages && at.kind !== "epub" && e.place ? make("small", { textContent: e.place }) : null);
    b.style.setProperty("--d", e.depth);
    return make("li", {}, b);
  }));
  markContents(at);
}
function markContents(at) {
  if (!at.entries || at.kind === "epub") return;
  let now = -1;
  at.entries.forEach((e, i) => { if (e && e.place && e.place <= at.page) now = i; });
  document.querySelectorAll("#contents button").forEach((b, i) => { b.style.fontWeight = i === now ? 650 : ""; });
}

/* Find */
function openFind() {
  if ($("findBtn").hidden) return;
  $("findBar").hidden = false;
  $("findBox").focus();
  $("findBox").select();
}
function closeFind() {
  if ($("findBar").hidden) return;
  $("findBar").hidden = true;
  $("findBox").value = "";
  $("findCount").textContent = "";
  tell("c");
}
let findTimer = 0;
$("findBox").addEventListener("input", () => {
  clearTimeout(findTimer);
  findTimer = setTimeout(() => {
    const q = $("findBox").value;
    if (!q) $("findCount").textContent = "";
    tell(q ? `q${q}` : "c");
  }, 200);
});
$("findBox").addEventListener("keydown", (e) => {
  if (e.key === "Enter") { e.preventDefault(); tell(e.shiftKey ? "p" : "n"); }
});

const goToPage = attempt(async () => {
  const at = top();
  const input = make("input", { type: "number", min: 1, max: at.pages, value: at.page, inputMode: "numeric" });
  input.setAttribute("aria-label", "Page");
  setTimeout(() => input.select());
  const n = await ask({
    title: "Go to page", body: [make("p", { textContent: `1 to ${at.pages}` }), input],
    buttons: [["Cancel", null], ["Go", () => Number(input.value), true]],
  });
  if (n) tell(`g${Math.min(at.pages, Math.max(1, Math.floor(n)))}`);
});

const toggleNight = attempt(async () => {
  const at = top();
  at.night = !at.night;
  tell(at.night ? "i1" : "i0");
  drawTools(at);
  shelf.settings.night = at.night;
  await call("settings_set", { settings: shelf.settings });
});

const elsewhere = attempt(() => call("open_elsewhere", { id: top().doc.id }));

function print() {
  const at = top();
  if (!PRINTS.includes(at.kind) || at.failed) return;
  if (!phone()) return tell("P");
  if (at.kind === "pdf") attempt(() => call("print_pdf", { id: at.doc.id }))();
}

/* ---------------------------------------------------------------- menus and settings */

function hideMenu() {
  $("menu").hidden = true;
  document.querySelector(".menu-back")?.remove();
}

function showMenu() {
  if (!$("menu").hidden) return hideMenu();
  const at = top();
  const { doc } = at;
  const items = [];
  if (!$("zoomPart").hidden && !["image", "raster"].includes(at.kind)) items.push(["width", "Fit to width", () => tell("zw")]);
  if (!at.failed && PRINTS.includes(at.kind) && (!phone() || (at.kind === "pdf" && doc.path))) items.push(["print", "Print", print]);
  if (["md", "html"].includes(doc.kind) || (doc.kind === "image" && doc.ext === "svg")) {
    items.push(["text", at.asText ? "Show formatted" : "Show as text", () => { closeFrame(at); at.asText = !at.asText; drawReader(at); }]);
  }
  if (phone() && doc.path) items.push(["share", "Share", attempt(() => call("share", { id: doc.id }))]);
  if (doc.path) items.push(["out", "Open in another app", elsewhere]);
  if (!phone() && doc.path) items.push(["folder", "Show in folder", attempt(() => call("reveal", { id: doc.id }))]);
  items.push(["info", "Details", () => ask({
    title: doc.name,
    body: [make("p", { className: "said", textContent: [doc.label, size(doc.size), at.pages && `${at.pages} pages`].filter(Boolean).join(" · ") }),
      doc.path && !phone() ? make("p", { className: "said", textContent: doc.path }) : ""],
    buttons: [["Close", null, true]],
  })]);
  $("menu").replaceChildren(...items.map(([pic, text, act]) => {
    const b = make("button", { onclick: () => { hideMenu(); act(); } }, icon(pic), text);
    b.setAttribute("role", "menuitem");
    return b;
  }));
  document.body.append(make("div", { className: "menu-back", onclick: hideMenu }));
  $("menu").hidden = false;
  $("menu").firstChild.focus();
}

const AUTHOR = "https://www.linkedin.com/in/yovaraj";

/* Portable Vedora on Windows: no setup made it the app that opens documents, so it offers */
const chooseDefault = attempt(async () => {
  await call("default_reader", { act: "choose" });
  say("In Windows Settings, find Vedora and pick it for each kind of file.");
});

const offerDefault = attempt(async () => {
  if (!shelf.settings.offer || top().screen !== "home") return;
  const now = await invoke("default_reader", { act: "look" });
  if (!now || now === "default" || top().screen !== "home" || $("ask").open) return;
  const never = make("input", { type: "checkbox" });
  const yes = await ask({
    title: "Make Vedora your default reader?",
    body: [make("p", { textContent: "PDF, Word, Excel, PowerPoint and other documents would then open here when you double-click them." }),
      make("p", { textContent: "Windows asks you to confirm it: its Settings open next, where you pick Vedora for each kind of file." }),
      make("label", { className: "tick" }, never, "Don't ask again")],
    buttons: [["Not now", () => false], ["Open Settings", true, true]],
  });
  if (never.checked) { shelf.settings.offer = false; await call("settings_set", { settings: shelf.settings }); }
  if (yes) await chooseDefault();
});

const settings = attempt(async () => {
  const reader = await invoke("default_reader", { act: "look" });
  const s = shelf.settings;
  const theme = make("select", {}, ...[["system", "Same as device"], ["light", "Light"], ["dark", "Dark"]]
    .map(([value, textContent]) => make("option", { value, textContent })));
  theme.value = s.theme;
  theme.onchange = attempt(async () => { s.theme = theme.value; await call("settings_set", { settings: s }); });
  theme.setAttribute("aria-label", "Theme");
  const remember = make("input", { type: "checkbox", checked: s.remember });
  remember.setAttribute("aria-label", "Remember what I open");
  remember.onchange = attempt(async () => { s.remember = remember.checked; await call("settings_set", { settings: s }); refreshHome(); });
  const line = (title, detail, control) => make("div", { className: "set" },
    make("div", {}, make("span", { textContent: title }), detail && make("small", { textContent: detail })), control);
  const got = await ask({
    wide: true,
    body: [
      make("div", { className: "about" }, make("img", { src: "icon.svg", alt: "" }), make("b", { textContent: "VEDORA" }),
        make("small", { textContent: `Version ${shelf.version}` })),
      line("Theme", "", theme),
      line("Remember what I open", "Recent files and the page you were on. Kept on this device only; turning it off clears them.", remember),
      reader ? line("Default reader", { default: "Vedora opens some of your documents by default.", listed: "Vedora is in Windows' list, but opens nothing by default yet.", unlisted: "Open documents in Vedora when you double-click them." }[reader],
        make("div", { className: "pair" },
          reader === "unlisted" ? null : make("button", { type: "button", textContent: "Remove", onclick: attempt(async () => { $("ask").close(); await call("default_reader", { act: "remove" }); say("Vedora is off Windows' list of apps."); }) }),
          make("button", { type: "button", textContent: "Choose", onclick: () => { $("ask").close(); chooseDefault(); } }))) : "",
      line("Made by Yova", "linkedin.com/in/yovaraj", make("button", { type: "button", textContent: "Visit", onclick: attempt(() => call("follow_link", { url: AUTHOR })) })),
      line("Built with open source", "Based on Gander by Arjun Maniyani, and others", make("button", { type: "button", textContent: "Licences", onclick: () => { licences = true; $("ask").close(); } })),
      make("p", { textContent: "Vedora works offline. It has no account, no ads and no tracking, and sends nothing anywhere." }),
    ],
    buttons: [["Done", null, true]],
  });
  if (licences) { licences = false; reveal(await call("licences")); }
  return got;
});
let licences = false;

/* ---------------------------------------------------------------- keys, drops and starting */

function pressed(key) {
  const at = top();
  const reading = at.screen === "reader";
  if (key === "o") pickFile();
  else if (key === "w" || key === "ArrowLeft") back();
  else if (key === "Escape") { if (!$("menu").hidden) hideMenu(); else if (!$("findBar").hidden && reading) closeFind(); else back(); }
  else if (!reading) return;
  else if (key === "f") openFind();
  else if (key === "F3") tell("n");
  else if (key === "g" && at.pages) goToPage();
  else if (key === "p") print();
  else if (key === "+" || key === "=") tell("z+");
  else if (key === "-" || key === "_") tell("z-");
  else if (key === "0") tell("z0");
}
/* Only documents zoom: the web view would enlarge the whole window */
addEventListener("wheel", (e) => { if (e.ctrlKey) e.preventDefault(); }, { passive: false });
addEventListener("keydown", (e) => {
  const chord = (e.ctrlKey || e.metaKey) && !e.altKey;
  if ($("ask").open) { if (chord && /^[0+=\-_]$/.test(e.key)) e.preventDefault(); return; }
  if (chord && /^[fopgw0+=\-_]$/i.test(e.key)) { e.preventDefault(); pressed(e.key.toLowerCase()); }
  else if (e.key === "Escape" || e.key === "F3") { e.preventDefault(); pressed(e.key); }
  else if (e.altKey && e.key === "ArrowLeft") { e.preventDefault(); back(); }
});

/* Files another app sent, dropped on the window or named at launch */
const takeIncoming = attempt(async () => {
  const doc = await invoke("incoming");
  if (doc) reveal(doc);
});

for (const [id, pic, label] of [["openBtn", "file", "Open a file"], ["folderBtn", "folderPlus", "Add a folder"]]) $(id).append(icon(pic), label);
for (const [id, pic] of [["settingsBtn", "settings"], ["contentsBtn", "list"], ["findBtn", "search"], ["nightBtn", "moon"], ["turnBtn", "turn"],
  ["moreBtn", "more"], ["findPrev", "up"], ["findNext", "down"], ["findClose", "close"], ["prevFile", "left"], ["nextFile", "right"],
  ["zoomOut", "minus"], ["zoomIn", "plus"]]) $(id).append(icon(pic));
document.querySelectorAll(".back").forEach((b) => { b.append(icon("back")); b.onclick = back; });
document.querySelectorAll(".search span").forEach((s) => s.append(icon("search")));

$("openBtn").onclick = pickFile;
$("folderBtn").onclick = addFolder;
$("settingsBtn").onclick = settings;
$("recentSearch").querySelector("input").oninput = drawRecents;
$("clearBtn").onclick = attempt(async () => {
  const yes = await ask({ title: "Clear all recent files?", body: [make("p", { textContent: "The files themselves stay where they are." })], buttons: [["Cancel", null], ["Clear", true, true]] });
  if (yes) { await call("recents_clear"); refreshHome(); }
});
$("browseSearch").oninput = (e) => { top().wanted = e.target.value; drawItems(); };
$("sort").onchange = (e) => { top().sort = e.target.value; drawItems(); };
$("encodingBtn").onclick = chooseEncoding;
$("contentsBtn").onclick = () => { $("contents").hidden = !$("contents").hidden; };
$("findBtn").onclick = () => ($("findBar").hidden ? openFind() : closeFind());
$("findPrev").onclick = () => tell("p");
$("findNext").onclick = () => tell("n");
$("findClose").onclick = closeFind;
$("nightBtn").onclick = toggleNight;
$("turnBtn").onclick = () => tell("r");
$("moreBtn").onclick = showMenu;
$("pageBtn").onclick = goToPage;
$("zoomIn").onclick = () => tell("z+");
$("zoomOut").onclick = () => tell("z-");
$("zoomNow").onclick = () => tell("z0");
$("prevFile").onclick = () => step(-1);
$("nextFile").onclick = () => step(1);

window.__TAURI__.event.listen("vedora://incoming", takeIncoming);
addEventListener("vedora-incoming", takeIncoming);
refreshHome().then(takeIncoming, (e) => say(words(e))).then(offerDefault);
