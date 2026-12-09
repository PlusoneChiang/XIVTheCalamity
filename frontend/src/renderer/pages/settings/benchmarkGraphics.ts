import i18n from '../../i18n/index.ts';
import { handleApiResponse } from '../../utils/apiError.ts';
import { requireElement } from '../../utils/dom.ts';

const translationPrefix = 'settings.benchmark.graphics.';
const displayModes = ['windowed', 'fullscreen', 'borderless'] as const;

type GraphicsSettings = Record<string, number>;

interface GraphicsInfo {
  settings: GraphicsSettings;
  defaults: GraphicsSettings;
  desktopSize: { width: number; height: number } | null;
}

type Field =
  | { key: string; label: string; choices: readonly string[]; firstValue?: number }
  | { key: string; label: string; min: number; max: number };

const displayFields: readonly Field[] = [
  { key: 'SCREENMODE_DX11', label: 'mode', choices: displayModes },
  { key: 'SCREENWIDTH_DX11', label: 'width', min: 640, max: 16384 },
  { key: 'SCREENHEIGHT_DX11', label: 'height', min: 480, max: 16384 },
];

const qualityFields: readonly Field[] = [
  { key: 'Fps', label: 'fps', choices: ['off', '60 FPS'] },
  { key: 'GraphicsRezoUpscaleType', label: 'upscaling', choices: ['fsr', 'dlss'] },
  { key: 'GraphicsRezoScale', label: 'render_scale', min: 50, max: 100 },
  { key: 'DynamicRezoType', label: 'dynamic_resolution', choices: ['off', 'on'] },
  { key: 'DynamicRezoThreshold', label: 'dynamic_threshold', choices: ['always', 'below_30', 'below_60'] },
  { key: 'AntiAliasing_DX11', label: 'anti_aliasing', choices: ['off', 'fxaa', 'tscmaa_jitter', 'tscmaa'] },
  { key: 'ReflectionType_DX11', label: 'reflections', choices: ['off', 'standard', 'high', 'maximum'] },
  { key: 'ShadowTextureSizeType_DX11', label: 'shadow_resolution', choices: ['512', '1024', '2048'] },
  { key: 'TextureFilterQuality_DX11', label: 'texture_filtering', choices: ['trilinear', 'anisotropic'], firstValue: 1 },
  { key: 'TextureAnisotropicQuality_DX11', label: 'anisotropic_filtering', choices: ['4×', '8×', '16×'] },
  { key: 'SSAO_DX11', label: 'ambient_occlusion', choices: ['off', 'weak', 'strong', 'hbao_standard', 'hbao_quality', 'gtao_standard', 'gtao_quality'] },
  { key: 'CloudQuality', label: 'cloud_quality', choices: ['standard', 'high', 'maximum'] },
];

function addFields(container: HTMLElement, fields: readonly Field[]) {
  return fields.map(field => {
    const id = `benchmarkGraphics-${field.key}`;
    const label = document.createElement('label');
    label.htmlFor = id;
    label.dataset.i18n = translationPrefix + field.label;
    label.textContent = i18n.t(label.dataset.i18n);

    let control: HTMLInputElement | HTMLSelectElement;
    if ('choices' in field) {
      control = document.createElement('select');
      field.choices.forEach((choice, value) => {
        const option = new Option(choice, String(value + (field.firstValue ?? 0)));
        if (!/^\d/.test(choice)) {
          option.dataset.i18n = translationPrefix + choice;
          option.textContent = i18n.t(option.dataset.i18n);
        }
        control.append(option);
      });
    } else {
      control = document.createElement('input');
      control.type = 'number';
      control.min = String(field.min);
      control.max = String(field.max);
      control.step = '1';
    }
    control.id = id;
    control.required = true;
    const row = document.createElement('div');
    row.append(label, control);
    container.append(row);
    return { field, control, row };
  });
}

export function initBenchmarkGraphics(benchmarkPath: HTMLInputElement) {
  const dialog = requireElement<HTMLDialogElement>('#benchmarkGraphicsDialog');
  const form = requireElement<HTMLFormElement>('#benchmarkGraphicsForm');
  const fields = requireElement<HTMLFieldSetElement>('#benchmarkGraphicsFields');
  const openButton = requireElement<HTMLButtonElement>('#openBenchmarkGraphicsButton');
  const saveButton = requireElement<HTMLButtonElement>('#saveBenchmarkGraphicsButton');
  const resetButton = requireElement<HTMLButtonElement>('#resetBenchmarkGraphicsButton');
  const cancelButton = requireElement<HTMLButtonElement>('#cancelBenchmarkGraphicsButton');
  const summary = requireElement('#benchmarkGraphicsSummary');
  const desktopSize = requireElement('#benchmarkDesktopSize');
  const status = requireElement('#benchmarkGraphicsStatus');
  const error = requireElement('#benchmarkGraphicsError');
  const [mode, width, height] = addFields(requireElement('#benchmarkDisplayFields'), displayFields);
  const qualityControls = addFields(requireElement('#benchmarkQualityFields'), qualityFields);
  const textureFilter = requireElement<HTMLSelectElement>('#benchmarkGraphics-TextureFilterQuality_DX11');
  const controls = [mode, width, height, ...qualityControls];
  let current: GraphicsInfo | null = null;
  let request = 0;
  let loading = false;
  let saving = false;

  function updateSummary() {
    if (!current) {
      const message = !benchmarkPath.value ? 'choose_directory' : loading ? 'loading' : 'unavailable';
      summary.textContent = i18n.t(translationPrefix + message);
      return;
    }

    const { settings, desktopSize } = current;
    const modeName = i18n.t(translationPrefix + displayModes[settings.SCREENMODE_DX11]);
    const size = settings.SCREENMODE_DX11 === 2
      ? (desktopSize ? `${desktopSize.width} × ${desktopSize.height}` : i18n.t(translationPrefix + 'desktop_resolution'))
      : `${settings.SCREENWIDTH_DX11} × ${settings.SCREENHEIGHT_DX11}`;
    summary.textContent = `${modeName} · ${size}`;
  }

  function updateMode() {
    const borderless = mode.control.value === '2';
    for (const { control, row } of [width, height]) {
      control.disabled = borderless;
      row.hidden = borderless;
    }
    desktopSize.hidden = !borderless;
    const size = current?.desktopSize;
    desktopSize.textContent = size
      ? i18n.t(translationPrefix + 'desktop_size', size)
      : i18n.t(translationPrefix + 'desktop_resolution');
  }

  function updateTextureFilter() {
    for (const { field, control, row } of qualityControls) {
      if (field.key === 'TextureAnisotropicQuality_DX11') {
        control.disabled = row.hidden = textureFilter.value !== '2';
      }
    }
  }

  function fill(settings: GraphicsSettings) {
    for (const { field, control } of controls) {
      control.value = String(settings[field.key]);
    }
    updateMode();
    updateTextureFilter();
  }

  function setBusy() {
    fields.disabled = saveButton.disabled = resetButton.disabled = saving || loading || !current;
    cancelButton.disabled = saving;
    status.hidden = !loading && !saving;
    status.textContent = i18n.t(translationPrefix + (saving ? 'saving' : 'loading'));
  }

  function invalidate() {
    request += 1;
    current = null;
    loading = false;
    openButton.disabled = !benchmarkPath.value;
    updateSummary();
  }

  async function refresh() {
    invalidate();
    const path = benchmarkPath.value;
    if (!path) return;
    const load = request;
    loading = true;
    error.hidden = true;
    setBusy();
    updateSummary();
    try {
      const response = await window.xivtc.backend.call('/api/game/benchmark/graphics', {
        method: 'POST',
        body: { benchmarkPath: path },
      });
      const data = await handleApiResponse<GraphicsInfo>(response);
      if (load !== request || path !== benchmarkPath.value) return;
      current = data;
      if (dialog.open) fill(data.settings);
    } catch (failure) {
      if (load !== request || path !== benchmarkPath.value) return;
      error.textContent = failure instanceof Error ? failure.message : String(failure);
      error.hidden = false;
    } finally {
      if (load === request && path === benchmarkPath.value) {
        loading = false;
        setBusy();
        updateSummary();
      }
    }
  }

  openButton.addEventListener('click', () => {
    dialog.showModal();
    void refresh();
  });
  cancelButton.addEventListener('click', () => dialog.close());
  dialog.addEventListener('cancel', event => {
    if (saving) event.preventDefault();
  });
  mode.control.addEventListener('change', updateMode);
  textureFilter.addEventListener('change', updateTextureFilter);
  resetButton.addEventListener('click', () => {
    if (current) fill(current.defaults);
  });
  window.addEventListener('locale-changed', () => {
    updateMode();
    updateSummary();
  });

  form.addEventListener('submit', async event => {
    event.preventDefault();
    if (!current || loading || saving) return;
    const path = benchmarkPath.value;
    const settings: GraphicsSettings = {};
    for (const { field, control } of controls) {
      const value = Number(control.value);
      if (control.disabled && 'min' in field &&
        (!control.value || !Number.isInteger(value) || value < field.min || value > field.max)) {
        settings[field.key] = current.settings[field.key];
      } else {
        settings[field.key] = value;
      }
    }
    saving = true;
    error.hidden = true;
    setBusy();
    try {
      const response = await window.xivtc.backend.call('/api/game/benchmark/graphics/save', {
        method: 'POST',
        body: { benchmarkPath: path, settings },
      });
      const data = await handleApiResponse<GraphicsInfo>(response);
      if (path === benchmarkPath.value) {
        current = data;
        updateSummary();
      }
      dialog.close();
    } catch (failure) {
      error.textContent = failure instanceof Error ? failure.message : String(failure);
      error.hidden = false;
    } finally {
      saving = false;
      setBusy();
    }
  });

  invalidate();
  return { invalidate, refresh };
}
