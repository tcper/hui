/** The `hui` global that hui adds to every page. Reference it with `/// <reference types="hui-rs/client" />`. */
declare const hui: {
  invoke<T = unknown>(name: string, ...args: unknown[]): Promise<T>;
  on<T = unknown>(name: string, listener: (data: T) => void): () => void;
  off<T = unknown>(name: string, listener: (data: T) => void): void;
};
