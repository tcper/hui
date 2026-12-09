// Not published: compiled by `tsc -p npm/hui-rs` to check the type declarations.
const c = document.querySelector("hui-composer")!;
c.value = [{ type: "paragraph", content: [{ text: "hi", bold: true }, { chip: { kind: "user", id: "U1", label: "@ana" } }] }, { type: "code", text: "x" }];
c.addEventListener("trigger", (e) => console.log(e.detail.char, e.detail.query, e.detail.rect?.top));
c.addEventListener("submit", () => c.clear());
c.toggle("bold");
c.setBlock("bullet");
const block: "paragraph" | "bullet" | "number" | "quote" | "code" = c.formats.block;
console.log(block, c.markdown, c.isEmpty);
hui.invoke<string>("x");
export {};
