const $ = (id) => document.getElementById(id);
const list = $("list");
const input = $("input"); // <hui-composer>

const state = {
  channels: [],
  people: [],
  current: "general",
  messages: {}, // channel -> loaded messages, oldest first
  more: {}, // channel -> whether older messages exist
  unread: {},
  loading: false,
  file: null, // the File to send with the next message
  http: "", // the server's http:// origin, for files
  upload: null, // CHAT_UPLOAD_URL, if set
  uploading: null, // the attached file's upload: a promise of its URL
};
let ws;

const escape = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const color = (user) => `hsl(${[...user].reduce((h, c) => h + c.charCodeAt(0) * 47, 0) % 360}, 50%, 45%)`;
const clock = (t) => {
  const m = Math.floor(t / 60) % 1440;
  return `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
};

// Messages from people other than you are plain text with *bold*-style markers.
const format = (text) =>
  escape(text)
    .replace(/`([^`\n]+)`/g, "<code>$1</code>")
    .replace(/\*([^*\n]+)\*/g, "<b>$1</b>")
    .replace(/(^|\s)_([^_\n]+)_/g, "$1<i>$2</i>")
    .replace(/@(\w+)/g, '<span class="mention">@$1</span>')
    .replace(/\n/g, "<br>");

// Messages sent from the composer carry its blocks.
function render(blocks) {
  const inline = (content) =>
    content
      .map((item) => {
        if (item.chip) return `<span class="mention">${escape(item.chip.label)}</span>`;
        let html = escape(item.text).replace(/\n/g, "<br>");
        if (item.code) html = `<code>${html}</code>`;
        if (item.strike) html = `<s>${html}</s>`;
        if (item.italic) html = `<i>${html}</i>`;
        if (item.bold) html = `<b>${html}</b>`;
        if (item.link) html = `<a href="${escape(item.link)}">${html}</a>`;
        return html;
      })
      .join("");
  let html = "";
  blocks.forEach((b, i) => {
    const prev = blocks[i - 1]?.type, next = blocks[i + 1]?.type;
    if (b.type === "code") html += `<pre>${escape(b.text)}</pre>`;
    else if (b.type === "bullet" || b.type === "number") {
      const tag = b.type === "bullet" ? "ul" : "ol";
      if (prev !== b.type) html += `<${tag}>`;
      html += `<li style="margin-left:${b.indent * 1.5}em">${inline(b.content)}</li>`;
      if (next !== b.type) html += `</${tag}>`;
    } else if (b.type === "quote") html += `<blockquote>${inline(b.content)}</blockquote>`;
    else html += (i ? "<br>" : "") + inline(b.content);
  });
  return html;
}

const size = (n) => (n < 1024 ? n + " B" : n < 1 << 20 ? Math.round(n / 1024) + " KB" : (n / (1 << 20)).toFixed(1) + " MB");
const fileHtml = (f) =>
  !f ? ""
  : f.type.startsWith("image/") ? `<img class="image" src="${escape(f.url)}">`
  : `<a class="file" href="${escape(f.url)}"><span class="name">${escape(f.name)}</span><span class="size">${size(f.size)}</span></a>`;

function messageElement(m) {
  const el = document.createElement("div");
  el.className = "message";
  el.dataset.id = m.id;
  el.innerHTML = `<div class="avatar" style="background:${color(m.user)}">${escape(m.user[0].toUpperCase())}</div>
    <div class="body">
      <div class="meta"><span class="user">${escape(m.user)}</span><span class="time">${clock(m.time)}</span></div>
      <div class="text">${m.blocks ? render(m.blocks) : format(m.text)}</div>
      ${fileHtml(m.file)}
    </div>`;
  return el;
}

const nearBottom = () => list.scrollHeight - list.scrollTop - list.clientHeight < 40;
const toBottom = () => (list.scrollTop = list.scrollHeight);

function renderChannels() {
  const total = Object.values(state.unread).reduce((a, b) => a + b, 0);
  navigator.setAppBadge(total);
  $("channels").replaceChildren(
    ...state.channels.map((c) => {
      const a = document.createElement("a");
      a.className = c.id === state.current ? "channel current" : "channel";
      a.dataset.channel = c.id;
      a.innerHTML = `# ${c.id}${state.unread[c.id] ? `<span class="badge">${state.unread[c.id]}</span>` : ""}`;
      a.addEventListener("click", () => open(c.id));
      return a;
    }),
  );
}

function open(channel) {
  state.current = channel;
  state.unread[channel] = 0;
  $("title").textContent = "# " + channel;
  input.placeholder = "Message #" + channel;
  renderChannels();
  const loaded = state.messages[channel];
  $("messages").replaceChildren(...(loaded ?? []).map(messageElement));
  $("top").hidden = loaded ? !state.more[channel] : false;
  toBottom();
  if (!loaded) request(channel, null);
  input.focus();
}

function request(channel, before) {
  state.loading = true;
  ws.send(JSON.stringify({ type: "history", channel, before }));
}

function receive(event) {
  const data = JSON.parse(event.data);
  if (data.type === "channels") {
    state.channels = data.channels;
    state.people = data.people;
    open(state.current);
  } else if (data.type === "history") {
    state.loading = false;
    const older = data.messages;
    const first = !state.messages[data.channel];
    state.messages[data.channel] = [...older, ...(state.messages[data.channel] ?? [])];
    state.more[data.channel] = data.more;
    if (data.channel !== state.current) return;
    $("top").hidden = !data.more;
    const height = list.scrollHeight;
    $("messages").prepend(...older.map(messageElement));
    // Keep the messages that were on screen where they were.
    if (first) toBottom();
    else list.scrollTop += list.scrollHeight - height;
  } else if (data.type === "message") {
    const { channel, message } = data;
    if (state.messages[channel]) state.messages[channel].push(message);
    const here = channel === state.current;
    if (here && state.messages[channel]) {
      const stick = nearBottom() || message.user === "you";
      $("messages").append(messageElement(message));
      if (stick) toBottom();
    }
    if (message.user !== "you" && (!here || !document.hasFocus())) {
      if (!here) state.unread[channel] = (state.unread[channel] ?? 0) + 1;
      renderChannels();
      if (Notification.permission === "granted") {
        const note = new Notification(`${message.user} in #${channel}`, { body: message.text, tag: channel });
        note.onclick = () => open(channel);
      }
    }
  }
}

function connect() {
  hui.invoke("server").then((url) => {
    state.http = url.replace(/^ws/, "http");
    hui.invoke("upload").then((u) => (state.upload = u));
    ws = new WebSocket(url);
    ws.onopen = () => ($("status").textContent = "Connected");
    ws.onmessage = receive;
    ws.onclose = () => {
      $("status").textContent = "Reconnecting…";
      state.messages = {};
      setTimeout(connect, 1000);
    };
  });
}

// Older messages load when the top of the list scrolls into view.
new IntersectionObserver((entries) => {
  const channel = state.current;
  if (entries.some((e) => e.isIntersecting) && state.more[channel] && !state.loading) {
    request(channel, state.messages[channel][0].id);
  }
}, { root: list, rootMargin: "200px 0px 0px 0px" }).observe($("top"));

// The composer: Enter (submit) waits for the attached file's upload, if any, then sends the blocks.
input.addEventListener("submit", async () => {
  if ((input.isEmpty && !state.file) || state.sending) return;
  const message = { type: "send", channel: state.current, text: input.text, blocks: input.isEmpty ? null : input.value };
  if (state.file) {
    const f = state.file;
    state.sending = true;
    try {
      message.file = { name: f.name, size: f.size, type: f.type, url: await (state.uploading ?? start(f)) };
    } catch (e) {
      $("attachment").querySelector(".status").textContent = e.message;
      return;
    } finally {
      state.sending = false;
    }
  }
  ws.send(JSON.stringify(message));
  input.clear();
  attach(null);
});

// The toolbar: commands, and pressed states that follow the caret. Shortcut hints say
// Ctrl where the action key is Ctrl.
for (const button of document.querySelectorAll("#toolbar button")) {
  if (navigator.platform.startsWith("Win")) button.title = button.title.replaceAll("Cmd+", "Ctrl+");
  button.addEventListener("click", () => {
    if (button.dataset.style) input.toggle(button.dataset.style);
    else if (button.dataset.block) input.setBlock(button.dataset.block);
    else if (button.hasAttribute("data-link")) {
      $("url").hidden = false;
      $("url").focus();
      return;
    }
    input.focus();
  });
}
$("url").addEventListener("keydown", (e) => {
  if (e.key === "Escape" || e.key === "Enter") {
    e.preventDefault();
    if (e.key === "Enter" && $("url").value) input.link($("url").value);
    $("url").value = "";
    $("url").hidden = true;
    input.focus();
  }
});
input.addEventListener("formatchange", () => {
  const f = input.formats;
  for (const button of document.querySelectorAll("#toolbar button")) {
    const on = button.dataset.style ? f[button.dataset.style] : button.dataset.block ? f.block === button.dataset.block : !!f.link;
    button.classList.toggle("on", !!on);
  }
});

// Autocomplete: @people, #channels, :emoji. The composer says what was typed and where;
// the list here picks, and complete() puts the choice in.
const EMOJI = { smile: "😄", tada: "🎉", thumbsup: "👍", heart: "❤️", eyes: "👀", fire: "🔥", rocket: "🚀", wave: "👋" };
let suggestions = null;
function suggest(choices) {
  suggestions = choices.length ? { choices, pick: 0 } : null;
  const box = $("mentions");
  box.hidden = !suggestions;
  box.replaceChildren(
    ...choices.map((choice, i) => {
      const el = document.createElement("div");
      el.className = i === 0 ? "option picked" : "option";
      el.textContent = choice.label;
      el.addEventListener("mousedown", (e) => {
        e.preventDefault();
        pick(choice);
      });
      return el;
    }),
  );
}
function pick(choice) {
  input.complete(choice.value);
  suggest([]);
  input.focus();
}
input.addEventListener("trigger", (e) => {
  const { char, query } = e.detail;
  const q = query.toLowerCase();
  if (char === "@") suggest(state.people.filter((p) => p.startsWith(q)).map((p) => ({ label: "@" + p, value: { kind: "user", id: p, label: "@" + p } })));
  else if (char === "#") suggest(state.channels.filter((c) => c.id.startsWith(q)).map((c) => ({ label: "#" + c.id, value: { kind: "channel", id: c.id, label: "#" + c.id } })));
  else if (char === ":" && q) suggest(Object.entries(EMOJI).filter(([name]) => name.startsWith(q)).map(([name, emoji]) => ({ label: `${emoji} :${name}:`, value: emoji })));
  else suggest([]);
});
// While the list is open, its keys come before the composer's.
input.addEventListener("keydown", (e) => {
  if (!suggestions) return;
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    const n = suggestions.choices.length;
    suggestions.pick = (suggestions.pick + (e.key === "ArrowDown" ? 1 : n - 1)) % n;
    [...$("mentions").children].forEach((el, i) => (el.className = i === suggestions.pick ? "option picked" : "option"));
  } else if ((e.key === "Enter" || e.key === "Tab") && !e.isComposing) {
    e.preventDefault();
    pick(suggestions.choices[suggestions.pick]);
  } else if (e.key === "Escape") suggest([]);
});

// Attachments: a file from the 📎 picker, pasted or dropped. It uploads at once, as in Slack;
// if that fails, Enter tries again.
const MAX_FILE = 10 << 20;
async function attach(file) {
  state.file = null;
  state.uploading = null;
  const box = $("attachment");
  box.hidden = !file;
  box.replaceChildren();
  if (!file) return;
  const chip = document.createElement("div");
  chip.className = "chip";
  const remove = document.createElement("button");
  remove.textContent = "×";
  remove.title = "Remove";
  remove.addEventListener("click", () => attach(null));
  if (file.size > MAX_FILE) {
    chip.innerHTML = `<span class="status">${escape(file.name)} is ${size(file.size)}. Files can be up to 10 MB.</span>`;
    box.append(chip, remove);
    return;
  }
  state.file = file;
  chip.innerHTML = `<span class="name">${escape(file.name)}</span><span class="size">${size(file.size)}</span><span class="status"></span><div class="bar"><div class="fill"></div></div>`;
  if (file.type.startsWith("image/")) {
    const bytes = new Uint8Array(await file.arrayBuffer());
    let binary = "";
    for (let i = 0; i < bytes.length; i += 8192) binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
    const img = document.createElement("img");
    img.src = `data:${file.type};base64,${btoa(binary)}`;
    chip.prepend(img);
  }
  box.append(chip, remove);
  start(file).catch(() => {});
}

// Uploads the attached file, showing how it went on its chip.
function start(file) {
  const status = $("attachment").querySelector(".status");
  status.textContent = "Uploading…";
  const p = (state.uploading = upload(file));
  p.then(
    () => state.uploading === p && (status.textContent = "Uploaded"),
    (e) => {
      if (state.uploading !== p) return;
      state.uploading = null;
      status.textContent = e.message;
    },
  );
  return p;
}

// An echo endpoint (httpbin) answers with the bytes it received instead of a file URL.
const echoed = (data, type) =>
  data.startsWith("data:") ? data.replace(/^data:[^;,]*/, "data:" + type) : "data:text/plain;charset=utf-8," + encodeURIComponent(data);

// PUT the file to the server, filling the bar as it goes; resolves to the file's URL.
const upload = (file) =>
  new Promise((resolve, reject) => {
    const fill = $("attachment").querySelector(".fill");
    const xhr = new XMLHttpRequest();
    xhr.open("PUT", state.upload ?? state.http + "/files");
    xhr.responseType = "json";
    xhr.upload.onprogress = (e) => (fill.style.width = (100 * e.loaded) / e.total + "%");
    xhr.onload = () => {
      if (xhr.status !== 200) return reject(new Error(xhr.response?.error ?? `Upload failed (${xhr.status}).`));
      const { url, data } = xhr.response;
      resolve(typeof data === "string" ? echoed(data, file.type || "application/octet-stream") : url);
    };
    xhr.onerror = () => reject(new Error("Upload failed. Check the connection and press Enter to try again."));
    xhr.send(file);
  });

$("attach").addEventListener("click", () => $("picker").click());
$("picker").addEventListener("change", () => {
  attach($("picker").files[0] ?? null);
  input.focus();
});

input.addEventListener("paste", (e) => {
  if (e.clipboardData.files.length) attach(e.clipboardData.files[0]);
});
document.addEventListener("dragover", (e) => {
  if (!e.dataTransfer.types.includes("Files")) return;
  e.preventDefault();
  $("drop").hidden = false;
});
document.addEventListener("dragleave", () => ($("drop").hidden = true));
document.addEventListener("drop", (e) => {
  e.preventDefault();
  $("drop").hidden = true;
  if (e.dataTransfer.files.length) attach(e.dataTransfer.files[0]);
});

Notification.requestPermission();
connect();
