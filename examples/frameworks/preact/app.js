const { h, render } = preact;
const { useState } = preactHooks;
const html = htm.bind(h);

function App() {
  const [todos, setTodos] = useState([]);
  const [text, setText] = useState("");
  const add = (e) => {
    if (e.key !== "Enter" || !text.trim()) return;
    setTodos([...todos, { id: todos.length + 1, title: text.trim(), done: false }]);
    setText("");
  };
  const toggle = (id) => setTodos(todos.map((t) => (t.id === id ? { ...t, done: !t.done } : t)));
  const left = todos.filter((t) => !t.done).length;
  return html`
    <div class="app">
      <h1>Preact todos</h1>
      <input id="new" placeholder="What needs to be done?" value=${text} onInput=${(e) => setText(e.target.value)} onKeyDown=${add} />
      <ul>
        ${todos.map((t) => html`
          <li key=${t.id} class=${t.done ? "done" : ""}>
            <input class="toggle" type="checkbox" checked=${t.done} onChange=${() => toggle(t.id)} />
            <label>${t.title}</label>
          </li>`)}
      </ul>
      <footer id="left">${left} left</footer>
    </div>`;
}

render(html`<${App} />`, document.getElementById("root"));
