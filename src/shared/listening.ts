/**
 * Listening to Rust (or anything that starts listening asynchronously and
 * gives back how to stop): returns a stop function at once, usable before
 * the listener is ready. Called before then (a component gone that fast),
 * it stops the listener as soon as it's ready; after, at once; twice, once.
 * So an effect can simply `return listening(onX(...))`. A listener that
 * fails to start is logged to the console (the page has no other trace:
 * a menu or the close question would otherwise just never answer).
 * (In Java terms, a handle on a `CompletableFuture<Subscription>` whose
 * `cancel()` unsubscribes now, or tells the future to when it completes.)
 */
export function listening(started: Promise<() => void>): () => void {
  let stopped = false;
  let stop: (() => void) | undefined;
  void started.then(
    (fn) => {
      if (stopped) fn();
      else stop = fn;
    },
    (err: unknown) => console.error("Listening to the app failed:", err),
  );
  return () => {
    stopped = true;
    stop?.();
    stop = undefined;
  };
}

/**
 * Listens, then asks (once listening, or once it failed to): what Rust
 * has now, without missing a change between the two. Returns how to stop
 * listening, as {@link listening}.
 */
export function listenThenAsk(started: Promise<() => void>, ask: () => void): () => void {
  void started.then(ask, ask);
  return listening(started);
}
