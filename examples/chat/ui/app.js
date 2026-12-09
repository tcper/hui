const $ = (id) => document.getElementById(id);
const list = $("list");
const input = $("input");

const state = {
  channels: [],
  people: [],
  current: "general",
  messages: {}, // channel -> loaded messages, oldest first
  more: {}, // channel -> whether older messages exist
  unread: {},
  loading: false,
  image: null, // data URL of the attachment to send
};
let ws;

const escape = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const format = (text) =>
  escape(text)
    .replace(/`([^`\n]+)`/g, "<code>$1</code>")
    .replace(/\*([^*\n]+)\*/g, "<b>$1</b>")
    .replace(/(^|\s)_([^_\n]+)_/g, "$1<i>$2</i>")
    .replace(/@(\w+)/g, '<span class="mention">@$1</span>')
    .replace(/\n/g, "<br>");
const color = (user) => `hsl(${[...user].reduce((h, c) => h + c.charCodeAt(0) * 47, 0) % 360}, 50%, 45%)`;
const clock = (t) => {
  const m = Math.floor(t / 60) % 1440;
  return `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
};

function messageElement(m) {
  const el = document.createElement("div");
  el.className = "message";
  el.dataset.id = m.id;
  el.innerHTML = `<div class="avatar" style="background:${color(m.user)}">${escape(m.user[0].toUpperCase())}</div>
    <div class="body">
      <div class="meta"><span class="user">${escape(m.user)}</span><span class="time">${clock(m.time)}</span></div>
      <div class="text">${format(m.text)}</div>
      ${m.image ? `<img class="image" src="${m.image}">` : ""}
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

function send() {
  const text = input.value.trim();
  if (!text && !state.image) return;
  ws.send(JSON.stringify({ type: "send", channel: state.current, text, image: state.image }));
  input.value = "";
  input.rows = 1;
  attach(null);
}

// @mention completion: the word before the caret, if it starts with @.
let mention = null;
function findMention() {
  const caret = input.selectionStart;
  const m = /(^|\s)@(\w*)$/.exec(input.value.slice(0, caret));
  const names = m ? state.people.filter((p) => p.startsWith(m[2].toLowerCase())) : [];
  mention = names.length ? { start: caret - m[2].length - 1, end: caret, names, pick: 0 } : null;
  const box = $("mentions");
  box.hidden = !mention;
  if (mention) {
    box.replaceChildren(
      ...names.map((name, i) => {
        const el = document.createElement("div");
        el.className = i === mention.pick ? "option picked" : "option";
        el.textContent = "@" + name;
        el.addEventListener("mousedown", (e) => { e.preventDefault(); complete(name); });
        return el;
      }),
    );
  }
}
function complete(name) {
  input.setRangeText(`@${name} `, mention.start, mention.end, "end");
  mention = null;
  $("mentions").hidden = true;
  input.focus();
}

input.addEventListener("input", () => {
  input.rows = Math.min(6, input.value.split("\n").length);
  findMention();
});
input.addEventListener("keydown", (e) => {
  if (mention && /^(ArrowDown|ArrowUp)$/.test(e.key)) {
    e.preventDefault();
    mention.pick = (mention.pick + (e.key === "ArrowDown" ? 1 : mention.names.length - 1)) % mention.names.length;
    [...$("mentions").children].forEach((el, i) => (el.className = i === mention.pick ? "option picked" : "option"));
  } else if (mention && /^(Enter|Tab)$/.test(e.key) && !e.isComposing) {
    e.preventDefault();
    complete(mention.names[mention.pick]);
  } else if (e.key === "Escape" && mention) {
    mention = null;
    $("mentions").hidden = true;
  } else if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    // Enter that confirms an input method's word (isComposing) does not send.
    e.preventDefault();
    send();
  }
});

async function attach(file) {
  state.image = null;
  const box = $("attachment");
  box.hidden = !file;
  box.replaceChildren();
  if (!file) return;
  const bytes = new Uint8Array(await file.arrayBuffer());
  let binary = "";
  for (let i = 0; i < bytes.length; i += 8192) binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
  state.image = `data:${file.type};base64,${btoa(binary)}`;
  const img = document.createElement("img");
  img.src = state.image;
  const remove = document.createElement("button");
  remove.textContent = "×";
  remove.addEventListener("click", () => attach(null));
  box.append(img, remove);
}
const imageIn = (files) => [...files].find((f) => f.type.startsWith("image/") || /\.(png|jpe?g|gif|webp)$/i.test(f.name));

input.addEventListener("paste", (e) => {
  const image = imageIn(e.clipboardData.files);
  if (image) {
    e.preventDefault();
    attach(image);
  }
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
  const image = imageIn(e.dataTransfer.files);
  if (image) attach(image);
});

Notification.requestPermission();
connect();
