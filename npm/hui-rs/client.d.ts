/** The `hui` global that hui adds to every page. Reference it with `/// <reference types="hui-rs/client" />`. */
declare const hui: {
  invoke<T = unknown>(name: string, ...args: unknown[]): Promise<T>;
  on<T = unknown>(name: string, listener: (data: T) => void): () => void;
  off<T = unknown>(name: string, listener: (data: T) => void): void;
};

/** A run of text in a `<hui-composer>` value, or a chip (a mention, a channel, an emoji). */
type HuiComposerInline =
  | { text: string; bold?: true; italic?: true; strike?: true; code?: true; link?: string }
  | { chip: { kind: string; id: string; label: string } };

/** A block of a `<hui-composer>` value. */
type HuiComposerBlock =
  | { type: "paragraph" | "quote"; content: HuiComposerInline[] }
  | { type: "bullet" | "number"; indent: number; content: HuiComposerInline[] }
  | { type: "code"; text: string };

interface HuiComposerTrigger {
  /** The trigger character (`@`, `#`, `:`), or null when the trigger ended. */
  char: string | null;
  /** The text typed after the trigger character. */
  query: string;
  /** Where the caret is, for placing the suggestion list. */
  rect: DOMRect | null;
}

interface HuiComposerEventMap extends Omit<HTMLElementEventMap, "submit"> {
  /** Enter outside a list or code block, or Cmd+Enter. Cancelable. */
  submit: Event;
  /** The styles or block type at the caret changed; read `formats`. */
  formatchange: Event;
  /** An autocomplete trigger started, changed or ended. */
  trigger: CustomEvent<HuiComposerTrigger>;
}

/** `<hui-composer>`: a message composer in the style of Slack's. */
interface HuiComposerElement extends HTMLElement {
  value: HuiComposerBlock[];
  readonly text: string;
  readonly markdown: string;
  readonly isEmpty: boolean;
  placeholder: string;
  disabled: boolean;
  readonly formats: { bold: boolean; italic: boolean; strike: boolean; code: boolean; link: string | null; block: HuiComposerBlock["type"] };
  toggle(style: "bold" | "italic" | "strike" | "code"): void;
  setBlock(type: HuiComposerBlock["type"]): void;
  indent(): void;
  outdent(): void;
  link(url: string | null): void;
  insertText(text: string): void;
  insertChip(chip: { kind: string; id: string; label: string }): void;
  /** Replaces the word being completed with a chip (and a space) or with text. */
  complete(chipOrText: { kind: string; id: string; label: string } | string): void;
  clear(): void;
  undo(): void;
  redo(): void;
  addEventListener<K extends keyof HuiComposerEventMap>(type: K, listener: (this: HuiComposerElement, ev: HuiComposerEventMap[K]) => unknown, options?: boolean | AddEventListenerOptions): void;
  removeEventListener<K extends keyof HuiComposerEventMap>(type: K, listener: (this: HuiComposerElement, ev: HuiComposerEventMap[K]) => unknown, options?: boolean | EventListenerOptions): void;
}

interface HTMLElementTagNameMap {
  "hui-composer": HuiComposerElement;
}
