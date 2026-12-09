const bridge = () => {
  if (!globalThis.hui) throw new Error("hui-rs: not running inside hui; start the app with `npx hui dev` or `npx hui run`");
  return globalThis.hui;
};

/** Calls a Rust command registered with `App::command`. */
export const invoke = (name, ...args) => bridge().invoke(name, ...args);

/** Listens for events sent from Rust with `Emitter::emit`. Returns a function that stops listening. */
export const on = (name, listener) => bridge().on(name, listener);

/** Stops a listener added with `on`. */
export const off = (name, listener) => bridge().off(name, listener);

/** True when the page is running inside hui rather than a browser. */
export const isHui = () => typeof globalThis.hui?.invoke === "function";
