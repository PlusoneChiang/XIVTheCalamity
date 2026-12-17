import { ipcFetch } from '../../utils/ipc.ts';
import i18n from '../../i18n/index.ts';
import { handleApiResponse } from '../../utils/apiError.ts';
import { showAlert } from '../../utils/notice.ts';
import type { BenchmarkResult } from './benchmarkTypes.ts';

const translate = (key: string) => i18n.t('settings.benchmark.report.' + key);
const resultLabel = (key: string) => i18n.t('settings.benchmark.results.' + key);

function summary(result: BenchmarkResult) {
  const rank = resultLabel('rank.' + result.rank);
  return [
    'FINAL FANTASY XIV · Evercold Benchmark',
    `${resultLabel('score')} ${result.score.toLocaleString()} · ${rank}`,
    `${result.width} × ${result.height} · ${resultLabel('average')} ${result.averageFps.toFixed(2)}`,
  ];
}

function report(result: BenchmarkResult) {
  const { localTime, preset, fps, loadingMs, settings, environment } = result;
  return [
    ...summary(result),
    `${translate('date')} ${localTime}`,
    `${translate('preset')} ${i18n.t('settings.benchmark.graphics.' + (preset >= 0 && preset <= 4 ? 'preset_' + preset : 'custom'))}`,
    ...(fps.length ? [`${resultLabel('minimum')} ${Math.min(...fps)} · ${resultLabel('maximum')} ${Math.max(...fps)}`] : []),
    '', translate('scenes'), ...loadingMs.map((value, index) => `${index + 1}\t${value}`),
    ...(loadingMs.length ? [`${resultLabel('total')}	${loadingMs.reduce((sum, ms) => sum + ms, 0)}`] : []),
    ...(fps.length && !result.saveFailed ? [`DAT:s${localTime.replace(/\D/g, '')}.dat`] : []),
    '', translate('samples'), ...fps.map((value, index) => `${index + 1}\t${value}`),
    '', translate('settings'), JSON.stringify(settings, null, 2),
    ...(result.reportedSettings ? ['', '[SCORE]', JSON.stringify(result.reportedSettings, null, 2)] : []),
    '', translate('environment'), JSON.stringify(environment, null, 2), '',
  ].join('\n');
}

export function reportButton(result: BenchmarkResult) {
  const save = document.createElement('button');
  save.type = 'button';
  save.className = 'btn btn-secondary';
  save.textContent = translate('export');
  save.addEventListener('click', async () => {
    save.disabled = true;
    try {
      const response = await ipcFetch('/api/app/benchmark-report/save', {
        method: 'POST', body: { report: report(result) }
      });
      await handleApiResponse(response);
    } catch (error) {
      void showAlert(String(error), { kind: 'error' });
    } finally {
      save.disabled = false;
    }
  });
  return save;
}
