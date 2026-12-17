import i18n from '../../i18n/index.ts';
import { loadHistory, type BenchmarkResult } from './benchmarkTypes.ts';
import { ipcFetch } from '../../utils/ipc.ts';
import { applyTheme } from '../../utils/theme.ts';
import { reportButton } from './benchmarkReport.ts';
import './benchmarkResults.css';

const prefix = 'settings.benchmark.results.';
const t = (key: string, values?: Record<string, string | number>) => i18n.t(prefix + key, values);
const format = (value: number, digits = 0) => value.toLocaleString(i18n.getLocale(), {
  minimumFractionDigits: digits,
  maximumFractionDigits: digits,
});

function element<K extends keyof HTMLElementTagNameMap>(tag: K, content?: string) {
  const node = document.createElement(tag);
  if (content !== undefined) node.textContent = content;
  return node;
}

function chart(primary: number[], comparison: number[], width: number, height: number) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', `0 0 ${width} ${height}`);
  svg.setAttribute('role', 'img');
  svg.setAttribute('aria-label', [t('curve'), t('sample'), comparison.length ? t('legend') : ''].join(' '));
  function draw(tag: 'text' | 'path' | 'polyline', attrs: Record<string, string>, content?: string) {
    const node = document.createElementNS(ns, tag);
    for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
    if (content !== undefined) node.textContent = content;
    svg.append(node);
  }
  const count = Math.max(primary.length, comparison.length);
  const step = Math.ceil(Math.max(1, ...primary, ...comparison) / 20) * 5;
  const x = (index: number) => 36 + index * (width - 52) / Math.max(count - 1, 1);
  const y = (fps: number) => height - 24 - fps * (height - 36) / (step * 4);
  for (let i = 0; i <= 4; i++) {
    const fps = step * i;
    draw('path', { d: `M36 ${y(fps)}H${width - 16}`, class: 'grid' });
    draw('text', { x: '27', y: String(y(fps) + 4), 'text-anchor': 'end' }, format(fps));
  }
  const ticks = Math.min(4, count - 1);
  for (let i = 0; i <= ticks; i++) {
    const index = Math.round(i * (count - 1) / Math.max(1, ticks));
    draw('text', { x: String(x(index)), y: String(height - 5), 'text-anchor': 'middle' }, format(index + 1));
  }
  for (const [samples, style] of [[comparison, 'comparison'], [primary, 'primary']] as const) {
    if (!samples.length) continue;
    const points = samples.map((fps, index) => `${x(index)},${y(fps)}`);
    if (points.length === 1) points.push(`${x(0) + 2},${y(samples[0])}`);
    draw('polyline', { points: points.join(' '), class: style });
  }
  return svg;
}

function metrics(run: BenchmarkResult, reference?: BenchmarkResult) {
  const list = element('dl');
  list.className = 'benchmark-result-stats';
  function metric(key: string, value: number, other?: number, digits = 0) {
    const cell = element('div');
    const label = element('dt', t(key));
    if (key === 'score') label.append(element('strong', t('rank.' + run.rank)));
    cell.append(label, element('dd', format(value, digits)));
    if (other !== undefined) {
      const delta = Number((value - other).toFixed(digits));
      const change = element('b', (delta > 0 ? '+' : '') + format(delta, digits));
      change.className = delta > 0 ? 'gain' : delta < 0 ? 'loss' : '';
      const previous = element('small', t('reference') + ' ' + format(other, digits));
      previous.append(change);
      cell.append(previous);
    }
    list.append(cell);
  }
  metric('score', run.score, reference?.score);
  metric('average', run.averageFps, reference?.averageFps, 2);
  if (run.fps.length) {
    metric('minimum', Math.min(...run.fps), reference && Math.min(...reference.fps));
    metric('maximum', Math.max(...run.fps), reference && Math.max(...reference.fps));
  }
  return list;
}

function context(run: BenchmarkResult) {
  const { platform, wine, proton, graphics, maxFramerate, metalFxSpatialEnabled, metalFxSpatialFactor } = run.environment;
  const preset = i18n.t('settings.benchmark.graphics.' + (run.preset <= 4 ? 'preset_' + run.preset : 'custom'));
  return [run.localTime.replace('T', ' '), `${run.width} × ${run.height}`, preset, platform, wine || proton, graphics,
    maxFramerate ? t('limit', { fps: Number(maxFramerate) }) : '',
    metalFxSpatialEnabled ? `MetalFX ×${metalFxSpatialFactor}` : '',
  ].filter(Boolean).join(' · ');
}

function runLabel(result: BenchmarkResult) {
  return `${format(result.score)} · ${result.localTime.replace('T', ' ')}`;
}

function initBenchmarkResults() {
  const dialog = element('main');
  dialog.className = 'notice-dialog benchmark-results';
  dialog.setAttribute('aria-labelledby', 'benchmark-results-title');
  const title = element('h2');
  title.id = 'benchmark-results-title';
  const selectors = element('div');
  selectors.className = 'benchmark-result-selection form-group';
  const body = element('div');
  body.className = 'benchmark-result-body';
  const plot = element('div');
  plot.className = 'benchmark-result-plot';
  const status = element('p');
  status.setAttribute('role', 'status');
  const actions = element('div');
  actions.className = 'benchmark-result-actions';
  const close = element('button');
  close.type = 'button';
  const closeWindow = () => void ipcFetch('/api/window/close', { method: 'POST' });
  close.addEventListener('click', closeWindow);
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && !document.querySelector('dialog[open]')) closeWindow();
  });
  const header = element('header');
  header.append(title, selectors);
  const scroll = element('div');
  scroll.className = 'benchmark-result-scroll';
  scroll.append(body, status);
  dialog.append(header, scroll, actions);
  document.body.append(dialog);

  let runs: BenchmarkResult[] = [];
  let current: BenchmarkResult | undefined;
  let compare: BenchmarkResult | undefined;
  let historyMode = false;
  let loadFailed = false;
  let loading = false;
  let request = 0;

  function redraw() {
    if (!current?.fps.length || !plot.clientWidth || !plot.clientHeight) return;
    plot.replaceChildren(chart(current.fps, compare?.fps ?? [], plot.clientWidth, plot.clientHeight));
  }
  new ResizeObserver(redraw).observe(plot);

  function renderResult() {
    const expanded = body.querySelector('details')?.open ?? false;
    body.replaceChildren();
    actions.replaceChildren();
    if (current) {
      body.append(metrics(current, compare));
      if (current.fps.length) {
        const legend = element('div');
        legend.className = 'benchmark-result-legend';
        legend.append(element('h3', t('curve')), element('span', t('selected')));
        if (compare) legend.append(element('span', t('reference')));
        body.append(legend, plot);
        redraw();
      } else {
        body.append(element('p', t('no_curve')));
      }
      const times = current.loadingMs;
      if (times.length) {
        const row = element('div');
        row.className = 'benchmark-result-times';
        const seconds = (ms: number) => t('seconds', { seconds: format(ms / 1000, 3) });
        const total = element('strong', t('total'));
        total.append(element('b', seconds(times.reduce((sum, ms) => sum + ms, 0))));
        row.append(element('h3', t('loading')), total);
        times.forEach((ms, i) => {
          const item = element('span', t('scene', { scene: i + 1 }));
          item.append(element('b', seconds(ms)));
          row.append(item);
        });
        body.append(row);
      }
      const details = element('details');
      details.open = expanded;
      details.append(element('summary', t('details')));
      for (const run of [current, compare]) {
        if (!run) continue;
        const line = element('p');
        line.append(element('strong', t(run === current ? 'selected' : 'reference')), '  ', context(run));
        details.append(line);
      }
      body.append(details);
      actions.append(reportButton(current));
    }
    status.textContent = [
      loadFailed ? t('load_failed') : '',
      current?.saveFailed ? t('save_failed') : '',
      !current && !loadFailed ? t(loading ? 'loading_history' : 'none') : '',
    ].filter(Boolean).join('\n');
    status.hidden = !status.textContent;
    close.textContent = i18n.t('button.close');
    actions.append(close);
  }

  function render() {
    title.textContent = t(historyMode ? 'history' : 'title');
    selectors.replaceChildren();
    if (historyMode && runs.length) {
      const select = element('select');
      const label = element('label', t('run'));
      select.id = 'benchmark-results-run';
      label.htmlFor = select.id;
      for (const run of runs) select.add(new Option(runLabel(run), run.id));
      select.value = current?.id ?? '';
      select.addEventListener('change', () => {
        current = runs.find(run => run.id === select.value);
        if (!current?.fps.length || compare?.id === current.id) compare = undefined;
        render();
        document.getElementById(select.id)?.focus();
      });
      label.append(select);
      selectors.append(label);
    }

    const comparisons = runs.filter(run => run.id !== current?.id && run.fps.length);
    if (current?.fps.length && comparisons.length) {
      const picker = element('select');
      const label = element('label', t('compare'));
      picker.id = 'benchmark-results-compare';
      label.htmlFor = picker.id;
      picker.add(new Option(t('no_compare'), ''));
      for (const run of comparisons) picker.add(new Option(runLabel(run), run.id));
      picker.value = compare?.id ?? '';
      picker.addEventListener('change', () => {
        compare = comparisons.find(run => run.id === picker.value);
        renderResult();
      });
      label.append(picker);
      selectors.append(label);
    }
    selectors.hidden = !selectors.childElementCount;
    renderResult();
  }

  async function open(result?: BenchmarkResult) {
    const pending = ++request;
    runs = [];
    current = result;
    compare = undefined;
    loadFailed = false;
    loading = true;
    historyMode = result === undefined;
    body.replaceChildren();
    scroll.scrollTop = 0;
    render();
    try {
      const history = await loadHistory();
      if (pending !== request) return;
      runs = history;
      current ??= runs[0];
    } catch {
      if (pending !== request) return;
      loadFailed = true;
    }
    loading = false;
    render();
  }

  window.addEventListener('benchmark-open', event => {
    const { locale, theme, result } = (event as CustomEvent).detail;
    applyTheme(theme);
    i18n.setLocale(locale);
    document.documentElement.lang = i18n.getLocale();
    void open(result);
  });
}

initBenchmarkResults();
