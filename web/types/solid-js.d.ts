declare module 'solid-js' {
  export function createEffect<T>(
    compute: (prev?: T) => T,
    effect: (value: T, prev?: T) => void | (() => void),
  ): void;
  export function createEffect(fn: () => void): void;
  export function onSettled(fn: () => void | (() => void)): void;
  export function onCleanup(fn: () => void): void;
}
