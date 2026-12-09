import katex from 'katex';

export function renderMathText(container: HTMLElement, text: string): void {
  container.innerHTML = '';
  const parts = text.split(/(\$\$[^$]+\$\$|\$[^$]+\$)/g);
  for (const part of parts) {
    if (part.startsWith('$$') && part.endsWith('$$') && part.length >= 4) {
      const span = document.createElement('span');
      span.innerHTML = katex.renderToString(part.slice(2, -2), {
        throwOnError: false,
        displayMode: true,
        output: 'html',
      });
      container.appendChild(span);
    } else if (part.startsWith('$') && part.endsWith('$') && part.length >= 2) {
      const span = document.createElement('span');
      span.innerHTML = katex.renderToString(part.slice(1, -1), {
        throwOnError: false,
        displayMode: false,
        output: 'html',
      });
      container.appendChild(span);
    } else if (part) {
      container.appendChild(document.createTextNode(part));
    }
  }
}
