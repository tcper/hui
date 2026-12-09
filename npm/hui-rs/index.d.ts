/** Calls a Rust command registered with `App::command`. Resolves with its result, or rejects with its error. */
export function invoke<T = unknown>(name: string, ...args: unknown[]): Promise<T>;
/** Listens for events sent from Rust with `Emitter::emit`. Returns a function that stops listening. */
export function on<T = unknown>(name: string, listener: (data: T) => void): () => void;
/** Stops a listener added with `on`. */
export function off<T = unknown>(name: string, listener: (data: T) => void): void;
/** True when the page is running inside hui rather than a browser. */
export function isHui(): boolean;
