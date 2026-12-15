import "@testing-library/jest-dom/vitest";

// jsdom lacks these; Radix (Select, Tooltip) calls them.
const proto = Element.prototype as unknown as Record<string, unknown>;
for (const name of ["hasPointerCapture", "setPointerCapture", "releasePointerCapture", "scrollIntoView"]) {
  if (!proto[name]) proto[name] = () => {};
}
if (!("ResizeObserver" in globalThis)) {
  (globalThis as unknown as Record<string, unknown>).ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}
