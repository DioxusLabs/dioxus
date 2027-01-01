// The root interpreter class that holds state about the mapping between DOM and VirtualDom
// This always lives in the JS side of things, and is extended by the native and web interpreters

import { setAttributeInner } from "./set_attribute";

export type NodeId = number;

// Element decorated with the listener bookkeeping properties that the
// interpreter attaches at runtime.
interface ListenerElement extends Element {
  listening?: number;
}

// A stack entry pairs a DOM node with the ElementId it was pushed under, or
// `null` for nodes pushed positionally (e.g. cloned template children).
type StackEntry = [Node, NodeId | null];

export class BaseInterpreter {
  global: Map<string, { active: number; passive: number; callback: EventListener }>;
  listeners: WeakMap<Element, Map<string, { name: string; flags: number; callback?: EventListener }>>;

  root: HTMLElement;
  handler: (event: Event, capture: boolean) => void;
  resizeObserver: ResizeObserver;
  intersectionObserver: IntersectionObserver;

  nodes: Node[];
  stack: StackEntry[];

  // sledgehammer is generating this...
  m: any;

  constructor() {}

  initialize(root: HTMLElement, handler: ((event: Event, capture: boolean) => void) | null = null) {
    this.global = new Map();
    this.listeners = new WeakMap();
    this.root = root;

    this.nodes = [root];
    this.stack = [[root, 0]];

    this.handler = handler;

    // make sure to set the root element's ID so it still registers events
    root.setAttribute("data-dioxus-id", "0");
  }

  handleResizeEvent(entry: ResizeObserverEntry) {
    const target = entry.target;

    let event = new CustomEvent<ResizeObserverEntry>("resize", {
      bubbles: false,
      detail: entry,
    });

    target.dispatchEvent(event);
  }

  createResizeObserver(element: Element) {
    // Lazily create the resize observer
    if (!this.resizeObserver) {
      this.resizeObserver = new ResizeObserver((entries) => {
        for (const entry of entries) {
          this.handleResizeEvent(entry);
        }
      });
    }
    this.resizeObserver.observe(element);
  }

  removeResizeObserver(element: Element) {
    if (this.resizeObserver) {
      this.resizeObserver.unobserve(element);
    }
  }

  handleIntersectionEvent(entry: IntersectionObserverEntry) {
    const target = entry.target;

    let event = new CustomEvent<IntersectionObserverEntry>("visible", {
      bubbles: false,
      detail: entry,
    });

    target.dispatchEvent(event);
  }

  createIntersectionObserver(element: Element) {
    /// Lazily create the intersection observer
    if (!this.intersectionObserver) {
      this.intersectionObserver = new IntersectionObserver((entries) => {
        for (const entry of entries) {
          this.handleIntersectionEvent(entry);
        }
      });
    }
    this.intersectionObserver.observe(element);
  }

  removeIntersectionObserver(element: Element) {
    if (this.intersectionObserver) {
      this.intersectionObserver.unobserve(element);
    }
  }

  createListener(event_name: string, element: Element, flags: number) {
    let listeners = this.listeners.get(element);
    if (!listeners) this.listeners.set(element, (listeners = new Map()));
    const key = `${event_name}:${flags}`;
    if (listeners.has(key)) return;

    if (event_name === "resize") {
      this.createResizeObserver(element);
    } else if (event_name === "visible") {
      this.createIntersectionObserver(element);
    }

    const bubbles = (flags & 1) !== 0;
    const passive = (flags & 2) !== 0;
    const capture = (flags & 4) !== 0;
    let callback: EventListener | undefined;
    if (bubbles || capture) {
      // One root listener per phase preserves DOM phase ordering. It can be
      // passive only if every Dioxus handler in that phase is passive.
      const phase = `${event_name}:${capture}`;
      let delegated = this.global.get(phase);
      if (!delegated) {
        delegated = { passive: 0, active: 0, callback: event => this.handler(event, capture) };
        this.global.set(phase, delegated);
      }
      const previous = delegated.active + delegated.passive;
      const wasPassive = delegated.active === 0;
      if (passive) delegated.passive++;
      else delegated.active++;
      const isPassive = delegated.active === 0;
      if (previous === 0 || wasPassive !== isPassive) {
        if (previous !== 0) this.root.removeEventListener(event_name, delegated.callback, capture);
        this.root.addEventListener(event_name, delegated.callback, { capture, passive: isPassive });
      }
    } else {
      callback = event => this.handler(event, false);
      element.addEventListener(event_name, callback, { passive });
    }
    listeners.set(key, { name: event_name, flags, callback });
  }

  removeListener(element: Element, event_name: string, flags: number) {
    const listeners = this.listeners.get(element);
    const key = `${event_name}:${flags}`;
    const registered = listeners?.get(key);
    if (!registered) return;
    listeners!.delete(key);
    if (!listeners!.size) this.listeners.delete(element);

    if (event_name === "resize") {
      this.removeResizeObserver(element);
    } else if (event_name === "visible") {
      this.removeIntersectionObserver(element);
    }

    const capture = (flags & 4) !== 0;
    const passive = (flags & 2) !== 0;
    if (registered.callback) {
      element.removeEventListener(event_name, registered.callback);
    } else {
      const phase = `${event_name}:${capture}`;
      const delegated = this.global.get(phase)!;
      const wasPassive = delegated.active === 0;
      if (passive) delegated.passive--;
      else delegated.active--;
      if (delegated.active + delegated.passive === 0) {
        this.root.removeEventListener(event_name, delegated.callback, capture);
        this.global.delete(phase);
      } else if (!wasPassive && delegated.active === 0) {
        this.root.removeEventListener(event_name, delegated.callback, capture);
        this.root.addEventListener(event_name, delegated.callback, { capture, passive: true });
      }
    }
  }

  removeSubtreeListeners(node: Node) {
    if (!(node instanceof Element)) return;
    for (const element of [node, ...node.querySelectorAll("[data-dioxus-id]")]) {
      const listeners = this.listeners.get(element);
      if (!listeners) continue;
      for (const { name, flags } of listeners.values()) {
        this.removeListener(element, name, flags);
      }
    }
  }

  getNode(id: NodeId): Node {
    return this.nodes[id];
  }

  // Bind an ElementId to a DOM node. Used by the Rust hydration cursor to
  // record the nodes it matches against the server-rendered DOM.
  setNode(id: NodeId, node: Node) {
    this.nodes[id] = node;
  }

  // Attach an event listener to a previously-bound node. Mirrors
  // `addTopEventListener`, but addresses the element by id rather than the
  // working stack, so the Rust hydration cursor can drive it directly.
  setNodeListener(id: NodeId, event_name: string, flags: number) {
    const node = this.nodes[id] as ListenerElement;
    if (node.listening) node.listening += 1;
    else node.listening = 1;
    node.setAttribute("data-dioxus-id", `${id}`);
    this.createListener(event_name, node, flags);
  }

  pushRoot(node: Node) {
    this.stack.push([node, null]);
  }

  pushId(id: NodeId) {
    this.stack.push([this.nodes[id], id]);
  }

  popId(id: NodeId) {
    const entry = this.stack.pop();
    if (!entry) throw new Error("popId: empty stack");
    this.nodes[id] = entry[0];
  }

  setId(id: NodeId) {
    const top = this.stack[this.stack.length - 1];
    if (!top) throw new Error("setId: empty stack");
    this.nodes[id] = top[0];
    top[1] = id;
  }

  currentTopId(): NodeId {
    const id = this.stack[this.stack.length - 1][1];
    if (id == null) throw new Error("currentTopId: top node has no ElementId");
    return id;
  }

  child(index: number) {
    const parent = this.stack[this.stack.length - 1][0];
    const child = parent.childNodes[index];
    if (!child) throw new Error("child: index out of bounds");
    this.stack[this.stack.length - 1] = [child, null];
  }

  pop() {
    this.stack.pop();
  }

  createElementTop(tag: string, ns: string | null) {
    this.stack.push([
      ns ? document.createElementNS(ns, tag) : document.createElement(tag),
      null,
    ]);
  }

  createTextTop(text: string) {
    this.stack.push([document.createTextNode(text), null]);
  }

  cloneTop() {
    const node = this.stack[this.stack.length - 1][0];
    this.stack[this.stack.length - 1] = [node.cloneNode(true), null];
  }

  appendChildrenToTop(many: number) {
    const parentIdx = this.stack.length - many - 1;
    const parent = this.stack[parentIdx][0];
    const items = this.stack.splice(parentIdx + 1, many);
    this.applyChunk(items, parent, null);
  }

  replaceTopWith(many: number) {
    const targetIdx = this.stack.length - many - 1;
    const target = this.stack[targetIdx][0];
    const items = this.stack.splice(targetIdx + 1, many);
    this.stack.pop();
    this.removeSubtreeListeners(target);
    const parent = target.parentNode as Node;
    const next = target.nextSibling;
    (target as ChildNode).remove();
    this.applyChunk(items, parent, next);
  }

  insertAfterTop(many: number) {
    const anchorIdx = this.stack.length - many - 1;
    const anchor = this.stack[anchorIdx][0];
    const items = this.stack.splice(anchorIdx + 1, many);
    this.applyChunk(items, anchor.parentNode as Node, anchor.nextSibling);
  }

  insertBeforeTop(many: number) {
    const anchorIdx = this.stack.length - many - 1;
    const anchor = this.stack[anchorIdx][0];
    const items = this.stack.splice(anchorIdx + 1, many);
    this.applyChunk(items, anchor.parentNode as Node, anchor);
  }

  setTextTop(text: string) {
    this.stack[this.stack.length - 1][0].textContent = text;
  }

  removeTop() {
    const targetEntry = this.stack.pop();
    if (!targetEntry) return;
    const node = targetEntry[0];
    this.removeSubtreeListeners(node);
    (node as ChildNode).remove();
  }

  setTopAttribute(field: string, value: string, ns: string | null) {
    this.setAttributeInner(
      this.stack[this.stack.length - 1][0],
      field,
      value,
      ns,
    );
  }

  removeTopAttribute(field: string, ns: string | null) {
    const node = this.stack[this.stack.length - 1][0] as any;
    if (!ns) {
      switch (field) {
        case "value":
          node.value = "";
          node.removeAttribute("value");
          break;
        case "checked":
          node.checked = false;
          break;
        case "selected":
          node.selected = false;
          break;
        case "dangerous_inner_html":
          node.innerHTML = "";
          break;
        default:
          node.removeAttribute(field);
          break;
      }
    } else if (ns == "style") {
      node.style.removeProperty(field);
    } else {
      node.removeAttributeNS(ns, field);
    }
  }

  addTopEventListener(event_name: string, flags: number) {
    const node = this.stack[this.stack.length - 1][0] as ListenerElement;
    const id = this.currentTopId();
    if (node.listening) node.listening += 1;
    else node.listening = 1;
    node.setAttribute("data-dioxus-id", `${id}`);
    this.createListener(event_name, node, flags);
  }

  addTopForeignEventListener(event_name: string, flags: number) {
    const node = this.stack[this.stack.length - 1][0] as ListenerElement;
    const id = this.currentTopId();
    if (node.listening) node.listening += 1;
    else node.listening = 1;
    node.setAttribute("data-dioxus-id", `${id}`);

    if (event_name === "mounted") {
      (window as any).ipc.postMessage(
        this.sendSerializedEvent({
          name: event_name,
          element: id,
          data: null,
          bubbles: false,
        }),
      );
    } else {
      this.createListener(event_name, node, flags);
    }
  }

  removeTopEventListener(event_name: string, flags: number) {
    const node = this.stack[this.stack.length - 1][0] as ListenerElement;
    node.listening = (node.listening ?? 1) - 1;
    this.removeListener(node, event_name, flags);
    if (node.listening <= 0) {
      node.removeAttribute("data-dioxus-id");
    }
  }

  // Insert each node in `items` into `parent` before `cursorBefore`, appending
  // when `cursorBefore` is null. Insertion order is preserved.
  applyChunk(items: StackEntry[], parent: Node, cursorBefore: Node | null) {
    for (const [node] of items) {
      parent.insertBefore(node, cursorBefore);
    }
  }

  setAttributeInner(
    node: Node,
    field: string,
    value: string,
    ns: string | null,
  ) {
    setAttributeInner(node as HTMLElement, field, value, ns ?? "");
  }
}
