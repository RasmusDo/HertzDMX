export {};

// Since version 150, Chrome and WebView2 answer these with a promise, which TypeScript does not know yet. An effect that
// returns one makes React call it as a function later, and that empties the whole window. With these types it does not build.
declare global {
  interface Element {
    scrollIntoView(where?: boolean | ScrollIntoViewOptions): Promise<void>;
    scroll(options?: ScrollToOptions): Promise<void>;
    scroll(x: number, y: number): Promise<void>;
    scrollTo(options?: ScrollToOptions): Promise<void>;
    scrollTo(x: number, y: number): Promise<void>;
    scrollBy(options?: ScrollToOptions): Promise<void>;
    scrollBy(x: number, y: number): Promise<void>;
  }
}
