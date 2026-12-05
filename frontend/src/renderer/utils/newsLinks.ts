function installNewsLinks(bridgeUrl: string): void {
  if (window.top !== window) return;

  const openPopup = window.open.bind(window);
  const encode = encodeURIComponent;
  const Anchor = HTMLAnchorElement;
  const Url = URL;
  const path = Function.prototype.call.bind(Event.prototype.composedPath) as (event: Event) => EventTarget[];
  const stopDefault = Function.prototype.call.bind(Event.prototype.preventDefault);
  const stopPropagation = Function.prototype.call.bind(Event.prototype.stopImmediatePropagation);
  const getHref = Function.prototype.call.bind(
    Object.getOwnPropertyDescriptor(Anchor.prototype, 'href')!.get!
  ) as (element: HTMLAnchorElement) => string;
  const getAttribute = Function.prototype.call.bind(Element.prototype.getAttribute);
  const hasAttribute = Function.prototype.call.bind(Element.prototype.hasAttribute);
  const querySelector = document.querySelector.bind(document);
  const lowerCase = Function.prototype.call.bind(String.prototype.toLowerCase);

  const openLink = (event: MouseEvent) => {
    if (!event.isTrusted || event.button !== (event.type === 'auxclick' ? 1 : 0)) return;
    for (const element of path(event)) {
      if (!(element instanceof Anchor)) continue;
      if (!hasAttribute(element, 'href')) return;
      const base = querySelector('base[target]');
      const target = getAttribute(element, 'target') || (base && getAttribute(base, 'target')) || '';
      const opensNewTab = lowerCase(target) === '_blank'
        || event.button === 1 || event.ctrlKey || event.metaKey || event.shiftKey;
      const href = getHref(element);
      if (!href) return;
      const destination = new Url(href);
      if (destination.protocol !== 'http:' && destination.protocol !== 'https:') return;
      if (!opensNewTab && destination.hash) {
        const current = new Url(location.href);
        current.hash = '';
        destination.hash = '';
        if (current.href === destination.href) return;
      }
      stopDefault(event);
      stopPropagation(event);
      const bridge = opensNewTab ? bridgeUrl : bridgeUrl + '/same';
      openPopup(bridge + '?url=' + encode(href), '_blank', 'noopener');
      return;
    }
  };

  window.addEventListener('click', openLink, true);
  window.addEventListener('auxclick', openLink, true);
}
