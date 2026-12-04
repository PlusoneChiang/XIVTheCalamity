export function requireElement<K extends keyof HTMLElementTagNameMap>(selector: K, root?: ParentNode): HTMLElementTagNameMap[K];
export function requireElement<E extends Element = HTMLElement>(selector: string, root?: ParentNode): E;
export function requireElement<E extends Element>(selector: string, root: ParentNode = document): E {
  const element = root.querySelector<E>(selector);
  if (!element) throw new Error(`找不到必要的頁面元素 ${selector}`);
  return element;
}
