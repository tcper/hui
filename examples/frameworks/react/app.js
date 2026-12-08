const { createElement: e, useState } = React;

function App() {
  const [todos, setTodos] = useState([]);
  const [text, setText] = useState("");
  const add = (ev) => {
    if (ev.key !== "Enter" || !text.trim()) return;
    setTodos([...todos, { id: todos.length + 1, title: text.trim(), done: false }]);
    setText("");
  };
  const toggle = (id) => setTodos(todos.map((t) => (t.id === id ? { ...t, done: !t.done } : t)));
  const left = todos.filter((t) => !t.done).length;
  return e("div", { className: "app" },
    e("h1", null, "React todos"),
    e("input", { id: "new", placeholder: "What needs to be done?", value: text, onChange: (ev) => setText(ev.target.value), onKeyDown: add }),
    e("ul", null, todos.map((t) =>
      e("li", { key: t.id, className: t.done ? "done" : "" },
        e("input", { className: "toggle", type: "checkbox", checked: t.done, onChange: () => toggle(t.id) }),
        e("label", null, t.title)))),
    e("footer", { id: "left" }, `${left} left`));
}

ReactDOM.createRoot(document.getElementById("root")).render(e(App));
