import i18n from '../../i18n/index.ts';
import { loadHistory, type BenchmarkResult } from './benchmarkTypes.ts';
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

function chart(primary: number[], comparison: number[]) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 640 220');
  svg.setAttribute('role', 'img');
  svg.setAttribute('aria-label', [t('curve'), t('sample'), comparison.length ? t('legend') : ''].filter(Boolean).join('. '));
  svg.classList.add('benchmark-result-curve');
  function draw(tag: 'text' | 'path' | 'polyline', attrs: Record<string, string>, content?: string) {
    const node = document.createElementNS(ns, tag);
    for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
    if (content !== undefined) node.textContent = content;
    svg.append(node);
  }

  const count = Math.max(primary.length, comparison.length);
  const maximum = Math.max(1, ...primary, ...comparison);
  const step = Math.max(1, Math.ceil(maximum / 4 / 5) * 5);
  const x = (index: number) => 44 + index * 576 / Math.max(count - 1, 1);
  const y = (fps: number) => 174 - fps * 152 / (step * 4);
  draw('text', { x: '5', y: '12' }, 'FPS');
  for (let i = 0; i <= 4; i++) {
    const fps = step * i;
    draw('path', { d: `M44 ${y(fps)}h576`, class: 'grid' });
    draw('text', { x: '36', y: String(y(fps) + 4), 'text-anchor': 'end' }, format(fps));
  }
  draw('text', { x: '44', y: '192' }, '1');
  if (count > 1) draw('text', { x: '620', y: '192', 'text-anchor': 'end' }, format(count));
  draw('text', { x: '332', y: '212', 'text-anchor': 'middle' }, t('sample'));
  for (const [samples, style] of [[primary, 'primary'], [comparison, 'comparison']] as const) {
    if (samples.length === 0) continue;
    const points = samples.map((fps, index) => `${x(index)},${y(fps)}`);
    if (points.length === 1) points.push(`${x(0) + 2},${y(samples[0])}`);
    draw('polyline', { points: points.join(' '), class: style });
  }
  return svg;
}

function stats(entries: [string, string][]) {
  const list = element('dl');
  list.className = 'benchmark-result-stats';
  for (const [label, value] of entries) {
    const pair = element('div');
    pair.append(element('dt', label), element('dd', value));
    list.append(pair);
  }
  return list;
}

function runLabel(result: BenchmarkResult) {
  const date = new Date(result.localTime);
  const when = Number.isNaN(date.getTime()) ? result.localTime : date.toLocaleString(i18n.getLocale());
  return `${when} · ${format(result.score)} · ${result.width} × ${result.height}`;
}

export function initBenchmarkResults() {
  const dialog = element('dialog');
  dialog.className = 'notice-dialog benchmark-results';
  dialog.setAttribute('aria-labelledby', 'benchmark-results-title');
  const title = element('h2');
  title.id = 'benchmark-results-title';
  const selectors = element('div');
  selectors.className = 'benchmark-result-selection form-group';
  const body = element('div');
  const status = element('p');
  status.setAttribute('role', 'status');
  const actions = element('div');
  actions.className = 'benchmark-result-actions';
  const close = element('button');
  close.type = 'button';
  close.addEventListener('click', () => dialog.close());
  dialog.append(title, selectors, body, status, actions);
  document.body.append(dialog);

  let runs: BenchmarkResult[] = [];
  let current: BenchmarkResult | undefined;
  let compare: BenchmarkResult | undefined;
  let historyMode = false;
  let loadFailed = false;
  let loading = false;
  let request = 0;

  function renderResult() {
    body.replaceChildren();
    actions.replaceChildren();
    if (current) {
      const { score, averageFps, fps, loadingMs, width, height, rank, preset } = current;
      const detail = preset >= 0 && preset <= 4
        ? i18n.t('settings.benchmark.graphics.preset_' + preset)
        : i18n.t('settings.benchmark.graphics.custom');
      body.append(element('p', `${width} × ${height} · ${detail} · ${t('rank.' + rank)}`));
      const { platform, wine, proton, graphics, maxFramerate, metalFxSpatialEnabled, metalFxSpatialFactor } = current.environment;
      const environment = [platform, wine || proton, graphics,
        maxFramerate ? t('limit', { fps: Number(maxFramerate) }) : '',
        metalFxSpatialEnabled ? `MetalFX ×${metalFxSpatialFactor}` : '',
      ].filter(Boolean).join(' · ');
      if (environment) body.append(element('p', environment));
      const values: [string, string][] = [[t('score'), format(score)], [t('average'), format(averageFps, 2)]];
      if (fps.length) values.push([t('minimum'), format(Math.min(...fps))], [t('maximum'), format(Math.max(...fps))]);
      body.append(stats(values), element('h3', t('curve')));
      if (!fps.length) body.append(element('p', t('no_curve')));
      if (fps.length || compare?.fps.length) {
        body.append(chart(fps, compare?.fps ?? []));
        if (compare) {
          body.append(element('p', t('legend')), element('p', t('comparison_stats', {
            score: format(compare.score), fps: format(compare.averageFps, 2),
            delta: (averageFps > compare.averageFps ? '+' : '') + format(averageFps - compare.averageFps, 2)
          })));
        }
      }
      if (loadingMs.length) {
        const seconds = (ms: number) => t('seconds', { seconds: format(ms / 1000, 3) });
        const times: [string, string][] = loadingMs.map((ms, index) => [t('scene', { scene: index + 1 }), seconds(ms)]);
        times.push([t('total'), seconds(loadingMs.reduce((sum, ms) => sum + ms, 0))]);
        body.append(element('h3', t('loading')), stats(times));
      }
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
      selectors.append(label, select);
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
      selectors.append(label, picker);
    }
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
    render();
    if (!dialog.open) dialog.showModal();
    try {
      const history = await loadHistory();
      if (pending !== request || !dialog.open) return;
      runs = history;
      current ??= runs[0];
    } catch {
      if (pending !== request || !dialog.open) return;
      loadFailed = true;
    }
    loading = false;
    render();
  }

  window.addEventListener('locale-changed', () => {
    if (dialog.open) render();
  });

  return { show: (result: BenchmarkResult) => open(result), showHistory: () => open() };
}
