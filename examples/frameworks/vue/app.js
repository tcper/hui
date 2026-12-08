const { createApp, ref, computed } = Vue;

createApp({
  setup() {
    const todos = ref([]);
    const text = ref("");
    const add = () => {
      if (!text.value.trim()) return;
      todos.value.push({ id: todos.value.length + 1, title: text.value.trim(), done: false });
      text.value = "";
    };
    const left = computed(() => todos.value.filter((t) => !t.done).length);
    return { todos, text, add, left };
  },
  template: `
    <div class="app">
      <h1>Vue todos</h1>
      <input id="new" placeholder="What needs to be done?" v-model="text" @keydown.enter="add">
      <ul>
        <li v-for="t in todos" :key="t.id" :class="{ done: t.done }">
          <input class="toggle" type="checkbox" v-model="t.done">
          <label>{{ t.title }}</label>
        </li>
      </ul>
      <footer id="left">{{ left }} left</footer>
    </div>`,
}).mount("#root");
