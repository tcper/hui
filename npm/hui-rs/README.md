# hui-rs

Run your web front end as a native macOS app. [hui](https://github.com/tcper/hui) draws HTML and CSS with GPUI, the GPU UI toolkit behind Zed, and runs your JavaScript in an embedded engine. There is no browser inside, and the runtime is about 11 MB.

## Use it in a Vite project

```sh
npm i -D hui-rs
npx hui dev            # vite build --watch + a native window that reloads on save
npx hui run dist       # run the last build
npx hui bundle         # vite build, then a double-clickable <title>.app
```

React, Vue, Svelte and plain TypeScript projects from `npm create vite` run unchanged. Hash and history routers both work, `http(s)` links open in the system browser, and APIs need absolute URLs.

## Call Rust from the page

```ts
import { invoke, on } from "hui-rs";

const sum = await invoke<number>("add", 1, 2);
const stop = on<[number, number]>("progress", ([done, of]) => console.log(done, of));
```

The commands come from a Rust `main` that loads your build: `hui::App::dir("dist").command("add", |(a, b): (i64, i64)| a + b).run()`. See the [main README](https://github.com/tcper/hui#call-rust-from-javascript).

For the global `hui` object without imports, add `/// <reference types="hui-rs/client" />`.

## Platforms

macOS on Apple silicon and Intel. npm installs only the binary for your Mac (`hui-rs-darwin-arm64` or `hui-rs-darwin-x64`). On other systems, build the CLI with `cargo install hui-rs` and set `HUI_BINARY` to its path.
