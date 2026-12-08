const todos = [];
let filter = "all";
let nextId = 1;

const input = document.getElementById("new");
const list = document.getElementById("list");
const footer = document.getElementById("footer");
const count = document.getElementById("count");

function render() {
  list.textContent = "";
  for (const todo of todos) {
    if (filter === "active" && todo.done) continue;
    if (filter === "done" && !todo.done) continue;
    const li = document.createElement("li");
    li.dataset.id = todo.id;
    li.classList.toggle("done", todo.done);
    const box = document.createElement("input");
    box.type = "checkbox";
    box.className = "toggle";
    if (todo.done) box.setAttribute("checked", "");
    const label = document.createElement("label");
    label.textContent = todo.title;
    const del = document.createElement("button");
    del.className = "delete";
    del.textContent = "×";
    li.append(box, label, del);
    list.appendChild(li);
  }
  const left = todos.filter((t) => !t.done).length;
  count.textContent = `${left} ${left === 1 ? "item" : "items"} left`;
  footer.classList.toggle("hidden", todos.length === 0);
  for (const b of document.querySelectorAll(".filters button")) {
    b.classList.toggle("selected", b.dataset.filter === filter);
  }
}

input.addEventListener("keydown", (e) => {
  if (e.key !== "Enter") return;
  const title = input.value.trim();
  if (!title) return;
  todos.push({ id: nextId++, title, done: false });
  input.value = "";
  render();
});

const todoOf = (el) => todos.find((t) => t.id === Number(el.closest("li").dataset.id));

list.addEventListener("change", (e) => {
  if (!e.target.classList.contains("toggle")) return;
  todoOf(e.target).done = e.target.checked;
  render();
});

list.addEventListener("click", (e) => {
  if (!e.target.classList.contains("delete")) return;
  todos.splice(todos.indexOf(todoOf(e.target)), 1);
  render();
});

document.querySelector(".filters").addEventListener("click", (e) => {
  if (!e.target.dataset.filter) return;
  filter = e.target.dataset.filter;
  render();
});

document.getElementById("clear").addEventListener("click", () => {
  for (let i = todos.length - 1; i >= 0; i--) if (todos[i].done) todos.splice(i, 1);
  render();
});

render();
input.focus();
