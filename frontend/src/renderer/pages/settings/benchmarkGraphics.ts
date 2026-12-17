import i18n from '../../i18n/index.ts';
import { handleApiResponse } from '../../utils/apiError.ts';
import { requireElement } from '../../utils/dom.ts';

const translationPrefix = 'settings.benchmark.graphics.';
const displayModes = ['windowed', 'fullscreen', 'borderless'] as const;

type GraphicsSettings = Record<string, number>;

interface GraphicsInfo {
  settings: GraphicsSettings;
  defaults: GraphicsSettings;
  presets: GraphicsSettings[];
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

const upscalingKey = 'GraphicsRezoUpscaleType';
const switchChoices = ['off', 'on'] as const;

const qualityGroups: Record<string, readonly Field[]> = {
  resolution_group: [
    { key: 'GraphicsRezoScale', label: 'render_scale', min: 50, max: 100 },
    { key: 'DynamicRezoType', label: 'dynamic_resolution', choices: ['off', 'on'] },
    { key: 'DynamicRezoThreshold', label: 'dynamic_threshold', choices: ['always', 'below_30', 'below_60'] },
  ],
  quality_group: [
    { key: 'AntiAliasing_DX11', label: 'anti_aliasing', choices: ['off', 'fxaa', 'tscmaa_jitter', 'tscmaa'] },
    { key: 'ReflectionType_DX11', label: 'reflections', choices: ['off', 'standard', 'high', 'maximum'] },
    { key: 'LodType_DX11', label: 'lod', choices: switchChoices },
    { key: 'GrassEnableDynamicInterference', label: 'grass_interference', choices: switchChoices },
    { key: 'TranslucentQuality_DX11', label: 'translucent_quality', choices: ['standard', 'high'] },
    { key: 'GrassQuality_DX11', label: 'grass_quality', choices: ['off', 'standard', 'high', 'maximum'] },
    { key: 'CloudQuality', label: 'cloud_quality', choices: ['standard', 'high', 'maximum'] },
    { key: 'ParallaxOcclusion_DX11', label: 'parallax_occlusion', choices: switchChoices },
    { key: 'Tessellation_DX11', label: 'tessellation', choices: switchChoices },
    { key: 'GlareRepresentation_DX11', label: 'glare_representation', choices: ['standard', 'high'] },
  ],
  shadow_group: [
    { key: 'ShadowVisibilityTypeSelf_DX11', label: 'self_shadow', choices: switchChoices },
    { key: 'ShadowVisibilityTypeOther_DX11', label: 'other_shadow', choices: switchChoices },
    { key: 'ShadowLOD_DX11', label: 'shadow_lod', choices: switchChoices },
    { key: 'ShadowBgLOD', label: 'background_shadow_lod', choices: switchChoices },
    { key: 'ShadowTextureSizeType_DX11', label: 'shadow_resolution', choices: ['512', '1024', '2048'] },
    { key: 'ShadowCascadeCountType_DX11', label: 'shadow_cascades', choices: ['low', 'medium', 'high'] },
    { key: 'ShadowSoftShadowType_DX11', label: 'soft_shadows', choices: ['off', 'weak', 'strong'] },
    { key: 'ShadowLightValidType', label: 'light_shadows', choices: ['off', 'standard', 'high'] },
  ],
  texture_group: [
    { key: 'TextureRezoType', label: 'texture_resolution', choices: ['standard', 'high'] },
    { key: 'TextureAnisotropicQuality_DX11', label: 'anisotropic_filtering', choices: ['4×', '8×', '16×'] },
    { key: 'PhysicsTypeSelf_DX11', label: 'self_physics', choices: ['off', 'standard', 'high'] },
    { key: 'PhysicsTypeOther_DX11', label: 'other_physics', choices: ['off', 'standard', 'high'] },
  ],
  effects_group: [
    { key: 'Vignetting_DX11', label: 'vignetting', choices: switchChoices },
    { key: 'RadialBlur_DX11', label: 'radial_blur', choices: switchChoices },
    { key: 'SSAO_DX11', label: 'ambient_occlusion', choices: ['off', 'weak', 'strong', 'hbao_standard', 'hbao_quality', 'gtao_standard', 'gtao_quality'] },
    { key: 'Glare_DX11', label: 'glare', choices: ['standard', 'high'], firstValue: 1 },
    { key: 'DistortionWater_DX11', label: 'water_distortion', choices: ['off', 'standard', 'high'] },
    { key: 'DepthOfField_DX11', label: 'depth_of_field', choices: switchChoices },
  ],
};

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
  const preset = requireElement<HTMLSelectElement>('#benchmarkGraphicsPreset');
  const detailFields = requireElement('#benchmarkQualityFields');
  const upscaling = addFields(requireElement('#benchmarkDisplayFields'), [
    { key: upscalingKey, label: 'upscaling', choices: ['fsr', 'dlss'] },
  ]);
  const qualityControls = Object.entries(qualityGroups).flatMap(([group, groupFields]) => {
    const details = document.createElement('details');
    const header = document.createElement('summary');
    header.dataset.i18n = translationPrefix + group;
    header.textContent = i18n.t(header.dataset.i18n);
    const container = document.createElement('div');
    container.className = 'benchmark-options';
    details.append(header, container);
    detailFields.append(details);
    return addFields(container, groupFields);
  });
  const controls = [mode, width, height, ...upscaling, ...qualityControls];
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
    const index = presetIndex(settings);
    const quality = i18n.t(translationPrefix + (index < 0 ? 'custom' : `preset_${index}`));
    summary.replaceChildren(`${modeName} · ${size}`, document.createElement('br'), quality);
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

  function presetIndex(settings?: GraphicsSettings) {
    return current?.presets.findIndex(candidate =>
      qualityControls.every(({ field, control }) =>
        settings ? settings[field.key] === candidate[field.key] : control.value === String(candidate[field.key])
      )
    ) ?? -1;
  }

  function updatePreset() {
    const index = presetIndex();
    preset.value = index < 0 ? 'custom' : String(index);
  }

  function fill(settings: GraphicsSettings) {
    for (const { field, control } of controls) {
      control.value = String(settings[field.key]);
    }
    updateMode();
    updatePreset();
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
  for (const { control } of qualityControls) {
    control.addEventListener('input', updatePreset);
  }
  form.addEventListener('invalid', event => {
    const details = (event.target as HTMLElement).closest('details');
    if (details) details.open = true;
  }, true);
  preset.addEventListener('change', () => {
    const selection = current?.presets[Number(preset.value)];
    if (!selection) {
      updatePreset();
      return;
    }
    for (const { field, control } of qualityControls) {
      control.value = String(selection[field.key]);
    }
    updatePreset();
  });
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
