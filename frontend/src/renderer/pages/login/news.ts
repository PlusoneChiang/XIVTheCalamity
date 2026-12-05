import { showAlert } from '../../utils/notice.ts';
import { ipcFetch } from '../../utils/ipc.ts';
import i18n from '../../i18n/index.ts';

const LOCAL_IMAGE_HOSTS = new Set(['file.ffxiv.com.tw']);
type News = {
  banners?: { imageUrl: string; url: string }[];
  items?: { title: string; category: string; date: string; url: string; isPinned: boolean }[];
  moreUrl?: string;
};

const CATEGORIES = ['最新', '活動', '更新', '維護', '其他'];

function isLocalUrl(value: string, hosts: ReadonlySet<string>) {
  try {
    const url = new URL(value);
    return url.protocol === 'https:'
      && url.port === ''
      && url.username === ''
      && url.password === ''
      && hosts.has(url.hostname);
  } catch {
    return false;
  }
}

function isLocalImage(value: string) {
  return isLocalUrl(value, LOCAL_IMAGE_HOSTS);
}

function isLocalLink(value: string) {
  try {
    const url = new URL(value);
    return url.protocol === 'https:' && url.port === '' && url.username === '' && url.password === ''
      && url.hostname !== 'user.ffxiv.com.tw'
      && url.hostname !== 'xivthecalamity.ffxiv.com.tw'
      && (url.hostname === 'ffxiv.com.tw' || url.hostname.endsWith('.ffxiv.com.tw'));
  } catch {
    return false;
  }
}

async function openNews(url: string) {
  if (!isLocalLink(url)) return;
  try {
    const response = await ipcFetch('/api/app/open-news', { method: 'POST', body: { url } });
    if (!response.ok) throw new Error(`News window request failed (${response.status})`);
  } catch (error) {
    console.error('[News] Unable to open the news window:', error);
    void showAlert(i18n.locale === 'en-US' ? 'Unable to open the news window.' : '無法開啟新聞視窗。', { kind: 'error' });
  }
}

function localizedText(key: 'loading' | 'unavailable' | 'retry' | 'empty') {
  const english = i18n.locale === 'en-US';
  return english
    ? ({ loading: 'Loading official announcements…', unavailable: 'Official announcements are currently unavailable.', retry: 'Retry', empty: 'No announcements are available.' })[key]
    : ({ loading: '載入官方公告中…', unavailable: '目前無法載入官方公告。', retry: '重新整理', empty: '目前沒有可顯示的公告。' })[key];
}

function button(text: string, className: string, onClick: (event: MouseEvent) => void) {
  const element = document.createElement('button');
  element.type = 'button';
  element.className = className;
  element.textContent = text;
  element.addEventListener('click', onClick);
  return element;
}

function showError(container: HTMLElement) {
  container.replaceChildren();
  const status = document.createElement('div');
  status.className = 'local-news-status local-news-error';
  status.textContent = localizedText('unavailable');
  status.append(document.createElement('br'), button(localizedText('retry'), '', () => loadLocalNews(container)));
  container.append(status);
}

function renderNews(container: HTMLElement, news: News) {
  const banners = (news.banners || []).filter(banner => isLocalImage(banner.imageUrl) && isLocalLink(banner.url));
  const items = (news.items || []).filter(item => typeof item.title === 'string' && isLocalLink(item.url));
  if (items.length === 0) return showError(container);

  container.replaceChildren();
  if (banners.length) {
    let index = 0;
    const banner = document.createElement('div');
    banner.className = 'local-news-banner';
    const link = document.createElement('a');
    let image = document.createElement('img');
    let transitioning = false;
    let dots: HTMLDivElement | undefined;
    image.alt = '';
    link.href = '#';
    link.setAttribute('aria-label', i18n.locale === 'en-US' ? 'Open event announcement' : '查看活動公告');
    link.append(image);
    link.addEventListener('click', event => { event.preventDefault(); void openNews(banners[index].url); });
    const showBanner = async (nextIndex: number) => {
      const targetIndex = (nextIndex + banners.length) % banners.length;
      if (transitioning || (image.hasAttribute('src') && targetIndex === index)) return;
      transitioning = true;
      const incoming = document.createElement('img');
      incoming.alt = '';
      incoming.src = banners[targetIndex].imageUrl;
      try {
        await incoming.decode();
      } catch (error) {
        console.warn('[News] Failed to load banner:', error);
        transitioning = false;
        return;
      }
      const outgoing = image;
      const direction = nextIndex < index ? -1 : 1;
      index = targetIndex;
      link.href = banners[index].url;
      link.append(incoming);
      image = incoming;
      dots?.querySelectorAll('button').forEach((dot, dotIndex) => {
        dot.classList.toggle('active', dotIndex === index);
        dot.setAttribute('aria-pressed', String(dotIndex === index));
      });
      if (outgoing.hasAttribute('src') && typeof incoming.animate === 'function' && !window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
        const options: KeyframeAnimationOptions = { duration: 400, easing: 'ease-in-out', fill: 'forwards' };
        const animations = [
          outgoing.animate([{ opacity: 1, transform: 'translateX(0)' }, { opacity: 0, transform: `translateX(${-24 * direction}px)` }], options),
          incoming.animate([{ opacity: 0, transform: `translateX(${24 * direction}px)` }, { opacity: 1, transform: 'translateX(0)' }], options)
        ];
        await Promise.all(animations.map(animation => animation.finished.catch(() => {})));
        animations.forEach(animation => animation.cancel());
      }
      outgoing.remove();
      transitioning = false;
    };
    banner.append(link);
    if (banners.length > 1) {
      const previous = button('‹', 'previous', () => showBanner(index - 1));
      previous.setAttribute('aria-label', i18n.locale === 'en-US' ? 'Previous banner' : '上一則橫幅');
      const next = button('›', 'next', () => showBanner(index + 1));
      next.setAttribute('aria-label', i18n.locale === 'en-US' ? 'Next banner' : '下一則橫幅');
      banner.append(previous, next);
      const controls = document.createElement('div');
      controls.className = 'local-news-dots';
      dots = controls;
      banners.forEach((_, dotIndex) => {
        const dot = button('', dotIndex === 0 ? 'active' : '', () => showBanner(dotIndex));
        dot.setAttribute('aria-label', i18n.locale === 'en-US' ? `Banner ${dotIndex + 1}` : `第 ${dotIndex + 1} 則橫幅`);
        dot.setAttribute('aria-pressed', String(dotIndex === 0));
        controls.append(dot);
      });
      banner.append(controls);
    }
    showBanner(0);
    if (banners.length > 1 && !window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      const timer = setInterval(() => {
        if (!banner.isConnected) clearInterval(timer);
        else if (!document.hidden && !banner.matches(':hover, :focus-within')) showBanner(index + 1);
      }, 5000);
    }
    container.append(banner);
  }

  const groups = new Map(CATEGORIES.map(category => [category, category === '最新'
    ? items.slice(0, 10)
    : items.filter(item => item.category === category)]));
  const tabs = document.createElement('div');
  tabs.className = 'local-news-tabs';
  const list = document.createElement('div');
  list.className = 'local-news-list';
  const renderItems = (category: string) => {
    list.replaceChildren();
    const selectedItems = groups.get(category) ?? [];
    if (selectedItems.length === 0) {
      const empty = document.createElement('p');
      empty.className = 'local-news-status';
      empty.textContent = localizedText('empty');
      list.append(empty);
    }
    for (const item of selectedItems) {
      const row = document.createElement('div');
      row.className = 'local-news-item';
      const date = document.createElement('span'); date.className = 'local-news-date'; date.textContent = item.date || '';
      const type = document.createElement('span'); type.className = 'local-news-category'; type.textContent = item.category || '';
      const title = button('', 'local-news-title', () => void openNews(item.url));
      title.title = item.title;
      if (item.isPinned === true) {
        const badge = document.createElement('span');
        badge.className = 'local-news-pinned';
        badge.textContent = '置頂';
        title.append(badge);
      }
      const text = document.createElement('span');
      text.className = 'local-news-title-text';
      text.textContent = item.title;
      title.append(text);
      row.append(date, type, title);
      list.append(row);
    }
    tabs.querySelectorAll('button').forEach(tab => {
      const selected = tab.dataset.category === category;
      tab.classList.toggle('active', selected);
      tab.setAttribute('aria-pressed', String(selected));
    });
  };
  for (const category of CATEGORIES) {
    const tab = button(category, '', () => renderItems(category));
    tab.dataset.category = category;
    tab.setAttribute('aria-pressed', 'false');
    tabs.append(tab);
  }
  renderItems('最新');
  container.append(tabs, list);
  const moreUrl = news.moreUrl;
  if (moreUrl && isLocalLink(moreUrl)) {
    const footer = document.createElement('div');
    footer.className = 'local-news-footer';
    footer.append(button('更多公告 ›', 'local-news-more', () => void openNews(moreUrl)));
    container.append(footer);
  }
}

async function loadLocalNews(container: HTMLElement) {
  container.replaceChildren();
  const status = document.createElement('p');
  status.className = 'local-news-status';
  status.textContent = localizedText('loading');
  container.append(status);
  try {
    const response = await ipcFetch('/api/news');
    const payload = await response.json();
    if (!response.ok || !payload || typeof payload !== 'object' || !('success' in payload) || !payload.success || !('data' in payload) || !payload.data) throw new Error('News request failed');
    renderNews(container, payload.data as News);
  } catch (error) {
    console.warn('[News] Failed to load local news:', error);
    showError(container);
  }
}

export function initNews() {
  const local = document.getElementById('localNews');
  if (!local) return;
  loadLocalNews(local);
}
