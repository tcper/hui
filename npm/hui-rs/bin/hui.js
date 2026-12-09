#!/usr/bin/env node
// The `hui` command from npm. It runs the prebuilt binary for this machine, and in a Vite
// project `hui dev` also keeps `vite build --watch` running so the window reloads on save,
// and `hui bundle` runs `vite build` before making the app.
import { spawn, spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";

const require = createRequire(import.meta.url);

function binary() {
  if (process.env.HUI_BINARY) return process.env.HUI_BINARY;
  const pkg = `hui-rs-${process.platform}-${process.arch}`;
  try {
    return require.resolve(`${pkg}/bin/hui`);
  } catch {
    console.error(
      `hui-rs: there is no prebuilt binary for ${process.platform}-${process.arch} (looked for ${pkg}).\n` +
        "Build one with `cargo install hui-rs` and set HUI_BINARY to its path.",
    );
    process.exit(1);
  }
}

function viteBin(cwd) {
  try {
    const pkg = JSON.parse(readFileSync(join(cwd, "package.json"), "utf8"));
    const deps = { ...pkg.dependencies, ...pkg.devDependencies };
    if (!deps.vite) return null;
    const manifest = createRequire(join(cwd, "package.json")).resolve("vite/package.json");
    const bin = JSON.parse(readFileSync(manifest, "utf8")).bin;
    return join(dirname(manifest), typeof bin === "string" ? bin : bin.vite);
  } catch {
    return null;
  }
}

function run(command, args) {
  const child = spawn(command, args, { stdio: "inherit" });
  child.on("exit", (code, signal) => (signal ? process.kill(process.pid, signal) : process.exit(code ?? 0)));
  return child;
}

const args = process.argv.slice(2);
const vite = ["dev", "bundle"].includes(args[0]) ? viteBin(process.cwd()) : null;

if (vite && args[0] === "bundle") {
  const outDir = args[1] ?? "dist";
  const build = spawnSync(process.execPath, [vite, "build", "--outDir", outDir, "--emptyOutDir"], { stdio: "inherit" });
  if (build.status !== 0) process.exit(build.status ?? 1);
  run(binary(), ["bundle", outDir, ...args.slice(2)]);
} else if (!vite) {
  run(binary(), args);
} else {
  const outDir = args[1] ?? "dist";
  const index = join(outDir, "index.html");
  const builder = spawn(process.execPath, [vite, "build", "--watch", "--outDir", outDir, "--emptyOutDir"], {
    stdio: ["ignore", "inherit", "inherit"],
  });
  let window = null;
  const stop = () => {
    builder.kill();
    window?.kill();
  };
  process.on("SIGINT", stop);
  process.on("SIGTERM", stop);
  builder.on("exit", (code) => {
    window?.kill();
    process.exit(code ?? 0);
  });
  const start = setInterval(() => {
    if (!existsSync(index)) return;
    clearInterval(start);
    window = spawn(binary(), ["dev", outDir], { stdio: "inherit" });
    window.on("exit", (code) => {
      builder.kill();
      process.exit(code ?? 0);
    });
  }, 200);
}
