export function resolve(specifier, context, nextResolve) {
  if (specifier === 'solid-js') {
    const isSolid1 = context.parentURL?.includes('solid1');
    return {
      url: isSolid1 ? 'virtual:solid-js-v1' : 'virtual:solid-js-v2',
      shortCircuit: true,
    };
  }
  return nextResolve(specifier, context);
}

export function load(url, context, nextLoad) {
  if (url === 'virtual:solid-js-v2') {
    return {
      format: 'module',
      shortCircuit: true,
      source: `
        export function createEffect(...args) {
          return globalThis.__figraTestSolid.createEffect(...args);
        }
        export function onSettled(...args) {
          return globalThis.__figraTestSolid.onSettled(...args);
        }
        export function onCleanup(...args) {
          return globalThis.__figraTestSolid.onCleanup(...args);
        }
      `,
    };
  }
  if (url === 'virtual:solid-js-v1') {
    return {
      format: 'module',
      shortCircuit: true,
      source: `
        export function createEffect(...args) {
          return globalThis.__figraTestSolid1.createEffect(...args);
        }
        export function onCleanup(...args) {
          return globalThis.__figraTestSolid1.onCleanup(...args);
        }
      `,
    };
  }
  return nextLoad(url, context);
}
