import { showAlert } from '../../utils/notice.ts';
/**
 * Settings Page Logic
 */

import { requireElement } from '../../utils/dom.ts';
import type { AppConfig, GameLaunchResult, GlobalConfig } from '../../utils/contracts.ts';
import { handleApiResponse } from '../../utils/apiError.ts';
import '../../utils/polyfill.ts';
import i18n from '../../i18n/index.ts';
import { applyTheme } from '../../utils/theme.ts';
import { getLastUsedAccount, deleteOTPSecret, getAccountsWithProfiles, bindProfile, unbindProfile } from '../../utils/credentialsStore.ts';
import { getDalamudVersionDisplay } from './dalamudVersion.ts';
import { loadHistory, type BenchmarkResult } from './benchmarkTypes.ts';
import { initBenchmarkGraphics } from './benchmarkGraphics.ts';

let currentConfig: AppConfig | null = null;
let currentGlobalConfig: GlobalConfig | null = null;
let currentPlatform = 'win32';
let localProfiles = ['default'];
let currentSelectedProfile = 'default';
let startupActiveProfile = 'default';
let dalamudVersionInitialized = false;
let dalamudVersionRequestId = 0;
let profileDescriptions: Record<string, string> = {}; // Map of profileName -> description string

/**
 * Konami Code 偵測引擎 - 使用 KeyCode 避免大小寫問題
 */
const konamiCode = {
  // KeyCode 序列: ↑↑↓↓←→←→BA
  sequence: [38, 38, 40, 40, 37, 39, 37, 39, 66, 65],
  input: [] as number[],
  
  reset() {
    this.input = [];
  },
  
  isMatching(keyCode: number) {
    this.input.push(keyCode);
    
    // 檢查是否匹配
    const isMatch = this.input.length === this.sequence.length && 
                    this.input.every((code, index) => code === this.sequence[index]);
    
    // 只保留最後 10 個鍵
    if (this.input.length > this.sequence.length) {
      this.input.shift();
    }
    
    return isMatch;
  }
};


/**
 * Initialize settings page
 */
async function init() {
  console.log('[Settings] Initializing settings page');
  
  // Wrap window.close to log stack traces
  const originalClose = window.close;
  window.close = function() {
    console.log('[Settings] window.close() triggered. Call stack:', new Error().stack);
    if (originalClose) {
      originalClose.call(this);
    }
  };
  
  // Detect platform and add body class (synchronous)
  detectPlatform();
  
  // Initialize tab navigation
  initTabNavigation();
  
  // Load configuration and apply theme/locale visuals on startup active profile load
  await loadGlobalConfig();
  await loadConfig(null, true);
  
  // Update Dalamud tab visibility based on configuration
  updateDalamudTabVisibility();
  
  // Initialize each tab
  initGlobalTab();
  initGeneralTab();
  initWineTab();
  initDalamudTab();
  initAboutTab();
  
  // Setup event listeners
  setupEventListeners();
  
  // Add Konami Code listener
  document.addEventListener('keydown', handleKonamiCodeInput);
  
  // Apply i18n
  i18n.updateElements();
  
  console.log('[Settings] Initialization complete');
}

/**
 * Detect platform and set body class
 */
function detectPlatform() {
  try {
    currentPlatform = window.xivtc.getPlatform();
    document.body.classList.add(`platform-${currentPlatform}`);
    console.log('[Settings] Platform detected:', currentPlatform);
  } catch (error) {
    console.error('[Settings] Failed to detect platform:', error);
    // Default to darwin (macOS) since that's our primary platform
    currentPlatform = 'darwin';
    document.body.classList.add('platform-darwin');
  }
}

/**
 * Initialize tab navigation
 */
function initTabNavigation() {
  const tabButtons = document.querySelectorAll('.tab-button');
  
  tabButtons.forEach(button => {
    button.addEventListener('click', () => {
      const tabId = (button as HTMLElement).dataset.tab;
      if (tabId) switchTab(tabId);
    });
  });
}

/**
 * Switch to a different tab
 */
function switchTab(tabId: string) {
  // Deactivate all tabs
  document.querySelectorAll('.tab-button').forEach(btn => {
    btn.classList.remove('active');
  });
  document.querySelectorAll('.tab-content').forEach(content => {
    content.classList.remove('active');
  });
  
  // Activate target tab
  const targetButton = document.querySelector(`[data-tab="${tabId}"]`);
  const targetContent = document.getElementById(`tab-${tabId}`);
  
  if (targetButton && targetContent) {
    targetButton.classList.add('active');
    targetContent.classList.add('active');
  }
}

/**
 * Load configuration from backend
 */
async function loadConfig(profile: string | null = null, applyVisuals = false) {
  try {
    const url = profile ? `/api/config?profile=${profile}` : '/api/config';
    const response = await window.xivtc.backend.call(url, {
      method: 'GET'
    });
    if (response.ok && response.data) {
      // Handle new API response format: { success: true, data: {...} }
      const configData = response.data.success ? response.data.data : response.data;
      currentConfig = configData;
      populateForm(currentConfig, applyVisuals);
      if (profile) {
        currentSelectedProfile = profile;
        profileDescriptions[profile] = configData.launcher?.description || '';
      }
      console.log('[Settings] Configuration loaded for profile:', profile || 'active', currentConfig);
    }
  } catch (error) {
    console.error('[Settings] Failed to load configuration:', error);
    showError(i18n.t('settings.load_failed'));
  }
}

/**
 * Show/hide elements marked with class "debug-only" based on Debug mode state
 */
function updateDebugOnlyVisibility() {
  const isDebug = currentGlobalConfig?.developmentMode || false;
  document.querySelectorAll('.debug-only').forEach(el => {
    (el as HTMLElement).style.display = isDebug ? '' : 'none';
  });
}

/**
 * Update Dalamud tab visibility based on configuration
 */
function updateDalamudTabVisibility() {
  const dalamudTabButton = document.querySelector('[data-tab="dalamud"]');
  const dalamudTabContent = document.getElementById('tab-dalamud');
  
  if (!currentGlobalConfig?.showDalamudTab) {
    if (dalamudTabButton?.classList.contains('active')) switchTab('general');
    // Hide Dalamud tab
    if (dalamudTabButton) {
      dalamudTabButton.classList.add('hidden');
      dalamudTabButton.classList.remove('active');
      console.log('[Settings] Dalamud tab button hidden');
    }
    if (dalamudTabContent) {
      dalamudTabContent.classList.add('hidden');
      dalamudTabContent.classList.remove('active');
      console.log('[Settings] Dalamud tab content hidden');
    }
  } else {
    // Show Dalamud tab
    if (dalamudTabButton) {
      dalamudTabButton.classList.remove('hidden');
      console.log('[Settings] Dalamud tab button shown');
    }
    if (dalamudTabContent) {
      dalamudTabContent.classList.remove('hidden');
      console.log('[Settings] Dalamud tab content shown');
    }
  }
}

/**
 * Populate form with current configuration
 */
function populateForm(config: AppConfig | null, applyVisuals = false) {
  if (!config) return;
  
  // General settings
  if (config.launcher) {
    requireElement<HTMLSelectElement>('#language').value = config.launcher.language || 'zh-TW';
    if (applyVisuals) {
      i18n.setLocale(config.launcher.language || 'zh-TW');
    }
    
    const savedTheme = config.launcher.theme || 'dark';
    const themeRadio = document.querySelector<HTMLInputElement>(`input[name="theme"][value="${savedTheme}"]`);
    if (themeRadio) themeRadio.checked = true;
    if (applyVisuals) {
      applyTheme(savedTheme);
    }

  }
  
  // Wine settings
  const wineRuntime = requireElement<HTMLSelectElement>('#wineRuntime');
  wineRuntime.value = config.wine?.runtime ?? 'ffxiv-wine-11.23-x86_64';
  const gameModeLoader = config.wine?.gameModeLoaderEnabled;
  requireElement('#gameModeLoaderGroup').classList.toggle('hidden', typeof gameModeLoader !== 'boolean');
  requireElement<HTMLInputElement>('#gameModeLoaderEnabled').checked = gameModeLoader === true;
  updateWineRuntimeDetails();
  if (config.wine) {
    console.log('[Settings] Populating Wine settings:', JSON.stringify(config.wine));
    requireElement<HTMLInputElement>('#metalFxEnabled').checked = config.wine.metalFxSpatialEnabled || false;
    requireElement<HTMLInputElement>('#metalFxFactor').value = String(config.wine.metalFxSpatialFactor || 2.0);
    requireElement<HTMLInputElement>('#metalFxFactor').disabled = !requireElement<HTMLInputElement>('#metalFxEnabled').checked;
    updateMetalFxFactorValue(config.wine.metalFxSpatialFactor || 2.0);
    requireElement<HTMLInputElement>('#hudEnabled').checked = config.wine.metal3PerformanceOverlay || false;
    requireElement<HTMLInputElement>('#hudScale').value = String(config.wine.hudScale || 1.0);
    updateHudScaleValue(config.wine.hudScale || 1.0);
    requireElement<HTMLInputElement>('#nativeResolution').checked = config.wine.nativeResolution || false;
    requireElement<HTMLInputElement>('#maxFramerate').value = String(config.wine.maxFramerate || 60);
    requireElement<HTMLInputElement>('#fsyncEnabled').checked = config.wine.fsyncEnabled || false;
    requireElement<HTMLInputElement>('#msyncEnabled').checked = config.wine.msync !== undefined ? config.wine.msync : true;
    requireElement<HTMLInputElement>('#useHomeAlias').checked = config.wine.useHomeAlias || false;
    requireElement<HTMLInputElement>('#wineDebug').value = config.wine.wineDebug || '';
    console.log('[Settings] wineDebug value from config:', config.wine.wineDebug, '-> input set to:', requireElement<HTMLInputElement>('#wineDebug').value);
    
    // Keyboard mapping (macOS only)
    requireElement<HTMLSelectElement>('#leftOptionMapping').value = config.wine.leftOptionIsAlt !== undefined ? String(config.wine.leftOptionIsAlt) : 'true';
    requireElement<HTMLSelectElement>('#rightOptionMapping').value = config.wine.rightOptionIsAlt !== undefined ? String(config.wine.rightOptionIsAlt) : 'true';
    requireElement<HTMLSelectElement>('#leftCommandMapping').value = config.wine.leftCommandIsCtrl !== undefined ? String(config.wine.leftCommandIsCtrl) : 'true';
    requireElement<HTMLSelectElement>('#rightCommandMapping').value = config.wine.rightCommandIsCtrl !== undefined ? String(config.wine.rightCommandIsCtrl) : 'true';
    

  }

  // Discord RPC bridge settings (macOS only) — no config fields to populate
  if (document.getElementById('installDiscordRpcButton')) {
    refreshDiscordRpcStatus();
  }

  if (currentPlatform === 'linux') populateProtonGeForm();
  
  // Dalamud settings
  if (config.dalamud) {
    requireElement<HTMLInputElement>('#dalamudEnabled').checked = config.dalamud.enabled || false;
    requireElement<HTMLInputElement>('#injectDelay').value = String(config.dalamud.injectDelay || 5000);
    requireElement<HTMLInputElement>('#safeMode').checked = config.dalamud.safeMode || false;
    const repoUrls = (config.dalamud.pluginRepoUrl || '').split(';').map(u => u.trim()).filter(Boolean);
    requireElement<HTMLTextAreaElement>('#pluginRepoUrl').value = repoUrls.join('\n');
    requireElement<HTMLInputElement>('#entryPointMode').checked = config.dalamud.useEntryPoint ?? true;
    const prerelease = requireElement<HTMLInputElement>('#useLatestPreRelease');
    prerelease.checked = !prerelease.disabled && config.dalamud.useLatestPreRelease === true;
    syncPreReleaseVersionVisibility();
    if (dalamudVersionInitialized) loadDalamudVersion();
  }
}

/**
 * Collect form data
 */
function collectFormData() {
  const alsaChannels = document.querySelector<HTMLInputElement>('#protongeWineAlsaChannels')?.value;
  const formData = {
    launcher: {
      language: requireElement<HTMLSelectElement>('#language').value,
      theme: document.querySelector<HTMLInputElement>('input[name="theme"]:checked')?.value || 'dark',
      description: profileDescriptions[currentSelectedProfile] || ''
    },
    game: currentConfig?.game || {},
    wine: {
      ...(currentPlatform === 'darwin' ? { runtime: requireElement<HTMLSelectElement>('#wineRuntime').value } : {}),
      metalFxSpatialEnabled: requireElement<HTMLInputElement>('#metalFxEnabled').checked,
      metalFxSpatialFactor: parseFloat(requireElement<HTMLInputElement>('#metalFxFactor').value),
      metal3PerformanceOverlay: requireElement<HTMLInputElement>('#hudEnabled').checked,
      hudScale: parseFloat(requireElement<HTMLInputElement>('#hudScale').value),
      nativeResolution: requireElement<HTMLInputElement>('#nativeResolution').checked,
      ...(currentPlatform === 'darwin' && typeof currentConfig?.wine?.gameModeLoaderEnabled === 'boolean'
        ? { gameModeLoaderEnabled: requireElement<HTMLInputElement>('#gameModeLoaderEnabled').checked }
        : {}),
      maxFramerate: parseInt(requireElement<HTMLInputElement>('#maxFramerate').value),
      fsyncEnabled: requireElement<HTMLInputElement>('#fsyncEnabled').checked,
      msync: requireElement<HTMLInputElement>('#msyncEnabled').checked,
      useHomeAlias: requireElement<HTMLInputElement>('#useHomeAlias').checked,
      wineDebug: requireElement<HTMLInputElement>('#wineDebug').value,
      leftOptionIsAlt: requireElement<HTMLSelectElement>('#leftOptionMapping').value === 'true',
      rightOptionIsAlt: requireElement<HTMLSelectElement>('#rightOptionMapping').value === 'true',
      leftCommandIsCtrl: requireElement<HTMLSelectElement>('#leftCommandMapping').value === 'true',
      rightCommandIsCtrl: requireElement<HTMLSelectElement>('#rightCommandMapping').value === 'true'
    },
    protonGe: {
      dxvkHudEnabled: document.querySelector<HTMLInputElement>('#protongeDxvkHudEnabled')?.checked || false,
      maxFramerate: parseInt(document.querySelector<HTMLInputElement>('#protongeMaxFramerate')?.value || '60'),
      gameModeEnabled: false, // GameMode disabled by default due to compatibility issues
      esyncEnabled: document.querySelector<HTMLInputElement>('#protongeEsyncEnabled')?.checked !== false,
      fsyncEnabled: document.querySelector<HTMLInputElement>('#protongeFsyncEnabled')?.checked !== false,
      wineAlsaSpacialEnabled: document.querySelector<HTMLInputElement>('#protongeWineAlsaSpacialEnabled')?.checked || false,
      wineAlsaChannels: alsaChannels ? parseInt(alsaChannels) : null,
      useProtonOptiscaler: document.querySelector<HTMLInputElement>('#protongeUseProtonOptiscaler')?.checked || false,
      useProtonDiscordBridge: document.querySelector<HTMLInputElement>('#protongeUseProtonDiscordBridge')?.checked || false,
      wineDebug: document.querySelector<HTMLInputElement>('#protongeWineDebug')?.value || '',
      extraEnvironmentVariables: parseExtraEnvVars(document.querySelector<HTMLTextAreaElement>('#protongeExtraEnvVars')?.value || ''),
      launchOptions: document.querySelector<HTMLInputElement>('#protongeLaunchOptions')?.value || '%command%'
    },
    discordRpc: {},
    dalamud: {
      enabled: requireElement<HTMLInputElement>('#dalamudEnabled').checked,
      injectDelay: parseInt(requireElement<HTMLInputElement>('#injectDelay').value),
      safeMode: requireElement<HTMLInputElement>('#safeMode').checked,
      pluginRepoUrl: (requireElement<HTMLTextAreaElement>('#pluginRepoUrl').value || '').split('\n').map(u => u.trim()).filter(Boolean).join(';'),
      useEntryPoint: requireElement<HTMLInputElement>('#entryPointMode').checked,
      useLatestPreRelease: requireElement<HTMLInputElement>('#useLatestPreRelease').checked
    }
  };
  return formData;
}

async function loadGlobalConfig() {
  try {
    const response = await window.xivtc.backend.call('/api/config/global', { method: 'GET' });
    if (!response.ok || !response.data) throw new Error(response.data?.error?.message || response.statusText || 'Load failed');
    const config: GlobalConfig | null | undefined = response.data.success ? response.data.data : response.data;
    if (!config) throw new Error('Load failed');
    currentGlobalConfig = config;
    requireElement<HTMLInputElement>('#testMode').checked = config.developmentMode === true;
    requireElement<HTMLInputElement>('#enablePreRelease').checked = config.enablePreRelease === true;
    requireElement<HTMLInputElement>('#gamePath').value = config.gamePath || '';
    updateDebugOnlyVisibility();
    updateTestModeControls();
  } catch (error) {
    console.error('[Settings] Failed to load global settings:', error);
    showError(i18n.t('settings.load_failed'));
  }
}

function collectGlobalConfig() {
  return {
    developmentMode: requireElement<HTMLInputElement>('#testMode').checked,
    enablePreRelease: requireElement<HTMLInputElement>('#enablePreRelease').checked,
    gamePath: requireElement<HTMLInputElement>('#gamePath').value,
    showDalamudTab: currentGlobalConfig?.showDalamudTab === true
  };
}

async function saveFormConfig(profile: string, formData: ReturnType<typeof collectFormData>, globalData: GlobalConfig) {
  const { wine, protonGe, ...profileData } = formData;
  const profileResponse = await window.xivtc.backend.call(`/api/config?profile=${profile}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: profileData
  });
  await handleApiResponse(profileResponse);

  const globalResponse = await window.xivtc.backend.call('/api/config/global', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: {
      ...globalData,
      ...(currentPlatform === 'darwin' ? { wine } : {}),
      ...(currentPlatform === 'linux' ? { protonGe } : {})
    }
  });
  currentGlobalConfig = await handleApiResponse<GlobalConfig>(globalResponse);

  if (currentPlatform === 'darwin') {
    const applyResponse = await window.xivtc.backend.call('/api/wine/apply-settings', { method: 'POST' });
    if (!applyResponse.ok) {
      console.error('[Settings] Failed to apply Wine settings:', applyResponse.data?.message);
      throw new Error(i18n.t('settings.apply_wine_failed'));
    }
    if (applyResponse.data?.wineRuntimePending === true) {
      await window.xivtc.events.send('config-changed', { wineRuntimePending: true });
    }
    await refreshDiscordRpcStatus();
  }
}

/**
 * Persist configuration. If closeWindow is true, closes the window on success;
 * otherwise shows a success notification.
 */
async function persistConfig(closeWindow: boolean) {
  try {
    if (!currentGlobalConfig) throw new Error(i18n.t('settings.load_failed'));
    showLoadingOverlay(i18n.t('settings.applying'));
    
    const selectedProfile = currentSelectedProfile;
    const formData = collectFormData();
    const globalData = collectGlobalConfig();
    
    const oldGamePath = currentGlobalConfig?.gamePath || '';
    const newGamePath = globalData.gamePath || '';
    const oldLocale = currentConfig?.launcher?.language || 'zh-TW';
    const newLocale = formData.launcher.language;
    if (oldLocale !== newLocale) {
      i18n.setLocale(newLocale);
    }
    
    applyTheme(formData.launcher.theme || 'dark');
    
    const gamePathChanged = !!(oldGamePath && newGamePath && oldGamePath !== newGamePath);
    const oldDalamudEnabled = currentConfig?.dalamud?.enabled || false;
    const oldUseLatestPreRelease = currentConfig?.dalamud?.useLatestPreRelease || false;
    const newDalamudEnabled = formData.dalamud?.enabled || false;
    const newUseLatestPreRelease = formData.dalamud?.useLatestPreRelease || false;
    const dalamudEnabledChanged = oldDalamudEnabled !== newDalamudEnabled ||
      (newDalamudEnabled && oldUseLatestPreRelease !== newUseLatestPreRelease);
    
    console.log('[Settings] Saving configuration for profile:', selectedProfile);
    
    await saveFormConfig(selectedProfile, formData, globalData);
    currentConfig = formData;
    updateDebugOnlyVisibility();
    updateDalamudTabVisibility();
    console.log('[Settings] Config and global settings saved successfully for profile:', selectedProfile);
    
    // Notify login page of config changes (language/theme/dalamud/gamepath)
    await window.xivtc.events.send('config-changed', {
      gamePathChanged,
      dalamudEnabledChanged: dalamudEnabledChanged ? newDalamudEnabled : undefined,
      newGamePath
    });
    
    hideLoadingOverlay();
    if (closeWindow) {
      window.close();
    } else {
      showNotification(i18n.t('settings.applied'));
    }
  } catch (error) {
    console.error('[Settings] Failed to save configuration:', error);
    hideLoadingOverlay();
    showError((error instanceof Error && error.message) || i18n.t('settings.save_failed'));
  }
}

/**
 * Save configuration
 */
async function saveConfig() {
  console.log('[Settings] saveConfig() called');
  return persistConfig(true);
}

/**
 * Apply configuration without closing the window
 */
async function applyConfig() {
  console.log('[Settings] applyConfig() called');
  return persistConfig(false);
}

/**
 * Initialize global settings
 */
function initGlobalTab() {
  requireElement('#testMode').addEventListener('change', updateTestModeControls);
  
  // Open LOG path
  requireElement('#openLogPathButton').addEventListener('click', async () => {
    try {
      const result = await window.xivtc.openLogFolder();
      if (!result.success) {
        throw new Error(result.message || i18n.t('settings.general.open_log_failed'));
      }
    } catch (error) {
      console.error('[Settings] Failed to open log folder:', error);
      void showAlert(`${i18n.t('settings.general.open_log_failed')}\n${error instanceof Error ? error.message : String(error)}`, { kind: 'error' });
    }
  });

  requireElement('#testLaunchButton').addEventListener('click', handleTestLaunch);
  initBenchmarkDialog();

  requireElement('#browseGamePathButton').addEventListener('click', async () => {
    try {
      const result = await window.xivtc.selectDirectory();
      if (result && result.success && result.path) {
        // 驗證遊戲目錄是否有效（需包含 boot 和 game 子目錄）
        const validation = await window.xivtc.validateGameDirectory(result.path);
        console.log('[Settings] Game directory validation:', validation);
        
        if (!validation.valid) {
          // 翻譯驗證原因
          let translatedReason = validation.reason;
          if (validation.reason === 'Directory does not exist') {
            translatedReason = i18n.t('login.game_setup.validation.not_exist');
          } else if (validation.reason === 'Missing required subdirectories (game, boot)') {
            translatedReason = i18n.t('login.game_setup.validation.missing_subdirs');
          }
          
          void showAlert(i18n.t('login.game_setup.error_invalid', { reason: translatedReason }), { kind: 'warning' });
          return;
        }
        
        requireElement<HTMLInputElement>('#gamePath').value = result.path;
      }
    } catch (error) {
      console.error('[Settings] Failed to browse game path:', error);
    }
  });
}

function initBenchmarkDialog() {
  const openButton = requireElement<HTMLButtonElement>('#runBenchmarkButton');
  const dialog = requireElement<HTMLDialogElement>('#benchmarkDialog');
  const form = requireElement<HTMLFormElement>('#benchmarkForm');
  const fields = requireElement<HTMLFieldSetElement>('#benchmarkForm fieldset');
  const benchmarkPath = requireElement<HTMLInputElement>('#benchmarkPath');
  const graphics = initBenchmarkGraphics(benchmarkPath);
  async function showResults(result?: BenchmarkResult) {
    await handleApiResponse(await window.xivtc.backend.call('/api/window/benchmark-results', {
      method: 'POST',
      body: { result, locale: i18n.getLocale(), theme: document.documentElement.dataset.theme },
    }));
  }
  const comparison = requireElement<HTMLSelectElement>('#benchmarkComparison');
  requireElement('#benchmarkHistory').addEventListener('click', () => {
    void showResults().catch(error => showAlert(String(error), { kind: 'error' }));
  });

  async function refreshComparisons() {
    const selected = comparison.value;
    comparison.length = 3;
    try {
      const history = await loadHistory();
      for (const run of history) {
        if (run.fps.length) {
          comparison.add(new Option(`${run.localTime.replace('T', ' ')} · ${run.width} × ${run.height} · ${run.score}`, run.id));
        }
      }
      if (Array.from(comparison.options).some(option => option.value === selected)) comparison.value = selected;
    } catch {
      error.textContent = i18n.t('settings.benchmark.history_unavailable');
      error.hidden = false;
    }
  }
  const localeSelect = requireElement<HTMLSelectElement>('#benchmarkLocale');
  const mode = requireElement<HTMLSelectElement>('#benchmarkMode');
  const appearance = requireElement<HTMLSelectElement>('#benchmarkAppearance');
  const costume = requireElement<HTMLSelectElement>('#benchmarkCostume');
  const appearanceOptions = requireElement('#benchmarkAppearanceOptions');
  const optionsHint = requireElement('#benchmarkOptionsHint');
  const error = requireElement('#benchmarkError');
  const overlay = requireElement('#gameRunningOverlay');
  const runningText = requireElement('#gameRunningText');
  let optionsRequest = 0;

  function clearOptions() {
    optionsRequest += 1;
    appearance.length = costume.length = 1;
    appearance.disabled = costume.disabled = true;
    optionsHint.hidden = true;
  }

  async function refreshOptions() {
    const previousLocale = localeSelect.value;
    const previousAppearance = appearance.value;
    const previousCostume = costume.value;
    clearOptions();
    const request = optionsRequest;
    if (!benchmarkPath.value) return;

    try {
      const response = await window.xivtc.backend.call('/api/game/benchmark/options', {
        method: 'POST',
        body: { benchmarkPath: benchmarkPath.value }
      });
      const { characters, costumes, casting, locale } = await handleApiResponse<{
        characters: Array<{ slot: number; name?: string }>;
        costumes: Array<{ id: number }>;
        casting: { slot: number | null; costume: number | null };
        locale: string;
      }>(response);
      if (request !== optionsRequest) return;
      if (localeSelect.value === previousLocale && Array.from(localeSelect.options).some(option => option.value === locale)) {
        localeSelect.value = locale;
      }

      for (const { slot, name } of characters) {
        const label = i18n.t('settings.benchmark.appearance_slot', { slot });
        appearance.add(new Option(name ? `${label} · ${name}` : label, String(slot)));
      }
      for (const { id } of costumes) {
        if (id === 0) continue;
        const nameKey = 'settings.benchmark.costume_' + id;
        const name = i18n.t(nameKey);
        if (name === nameKey) continue;
        const option = new Option(name, String(id));
        option.dataset.i18n = nameKey;
        costume.add(option);
      }
      appearance.value = casting.slot === null ? previousAppearance : String(casting.slot);
      costume.value = casting.costume === null ? previousCostume : String(casting.costume);
      if (appearance.selectedIndex < 0) appearance.selectedIndex = 0;
      if (costume.selectedIndex < 0) costume.selectedIndex = 0;
      appearance.disabled = appearance.length === 1;
      costume.disabled = costume.length === 1;
    } catch {
      if (request !== optionsRequest) return;
      optionsHint.textContent = i18n.t('settings.benchmark.options_unavailable');
      optionsHint.hidden = false;
    }
  }

  openButton.addEventListener('click', () => {
    error.hidden = true;
    dialog.showModal();
    void refreshComparisons();
    void refreshOptions();
    void graphics.refresh();
  });
  mode.addEventListener('change', () => {
    appearanceOptions.hidden = mode.value === 'characterCreator';
  });
  requireElement('#cancelBenchmarkButton').addEventListener('click', () => dialog.close());
  dialog.addEventListener('cancel', event => {
    if (fields.disabled) event.preventDefault();
  });

  benchmarkPath.addEventListener('input', () => {
    clearOptions();
    graphics.invalidate();
  });
  const refreshDirectory = () => {
    void refreshOptions();
    void graphics.refresh();
  };
  benchmarkPath.addEventListener('change', refreshDirectory);
  requireElement('#browseBenchmarkPath').addEventListener('click', async () => {
    error.hidden = true;
    const result = await window.xivtc.selectDirectory({ defaultPath: benchmarkPath.value || undefined });
    if (result.success && result.path) {
      if (benchmarkPath.value !== result.path) {
        clearOptions();
        graphics.invalidate();
      }
      benchmarkPath.value = result.path;
      refreshDirectory();
    } else if (!result.canceled) {
      error.textContent = i18n.t('settings.benchmark.browse_failed');
      error.hidden = false;
    }
  });

  form.addEventListener('submit', async event => {
    event.preventDefault();
    if (fields.disabled) return;
    let launched = false;
    fields.disabled = true;
    openButton.disabled = true;
    error.hidden = true;
    dialog.close();
    runningText.dataset.i18n = 'settings.benchmark.running';
    runningText.textContent = i18n.t('settings.benchmark.running');
    overlay.style.display = 'flex';
    try {
      const characterCreator = mode.value === 'characterCreator';
      const response = await window.xivtc.backend.call('/api/game/benchmark', {
        method: 'POST',
        body: {
          benchmarkPath: benchmarkPath.value,
          locale: localeSelect.value,
          mode: mode.value,
          comparison: comparison.value,
          appearanceSlot: !characterCreator && appearance.value ? Number(appearance.value) : null,
          costume: characterCreator ? 0 : Number(costume.value)
        }
      });
      const { launchId } = await handleApiResponse<GameLaunchResult>(response);
      launched = true;
      const exitResponse = await window.xivtc.backend.call(`/api/game/wait-exit?launchId=${encodeURIComponent(launchId)}`);
      const { exitCode, benchmarkResult } = await handleApiResponse<{
        exitCode: number | null;
        benchmarkResult: BenchmarkResult | null;
      }>(exitResponse);
      if (exitCode !== null && exitCode !== 0) {
        void showAlert(i18n.t('settings.benchmark.exit_error', { code: exitCode }), { kind: 'warning' });
      } else if (characterCreator) {
        await refreshOptions();
      } else if (benchmarkResult) {
        await showResults(benchmarkResult);
      } else {
        void showAlert(i18n.t('settings.benchmark.result_unavailable'));
      }
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      if (!launched) {
        error.textContent = message;
        error.hidden = false;
      } else {
        void showAlert(message, { kind: 'error' });
      }
    } finally {
      overlay.style.display = 'none';
      runningText.dataset.i18n = 'settings.dalamud.game_running';
      runningText.textContent = i18n.t('settings.dalamud.game_running');
      fields.disabled = false;
      openButton.disabled = false;
      if (!launched) dialog.showModal();
    }
  });
}

/**
 * Initialize General Tab
 */
function initGeneralTab() {
  const language = requireElement<HTMLSelectElement>('#language');
  language.addEventListener('change', () => {
    i18n.setLocale(language.value);
    i18n.updateElements();
  });
  
  // Clear OTP key
  requireElement('#clearOtpButton').addEventListener('click', async () => {
    try {
      
      // Get current/last used account
      const email = await getLastUsedAccount();
      
      if (!email) {
        void showAlert(i18n.t('settings.general.clear_otp_no_account'), { kind: 'warning' });
        return;
      }
      
      // Confirm deletion
      const confirmMessage = i18n.t('settings.general.clear_otp_confirm', { email });
      if (!confirm(confirmMessage)) {
        return;
      }
      
      // Delete OTP secret
      const success = await deleteOTPSecret(email);
      
      if (success) {
        void showAlert(i18n.t('settings.general.clear_otp_success', { email }));
        // 通知登入頁刷新帳號狀態
        window.xivtc.events.send('config-changed', {});
      } else {
        void showAlert(i18n.t('settings.general.clear_otp_not_found', { email }), { kind: 'warning' });
      }
    } catch (error) {
      console.error('[Settings] Failed to clear OTP secret:', error);
      void showAlert(i18n.t('settings.general.clear_otp_error'), { kind: 'error' });
    }
  });

  // Initialize profile section
  initProfileSection();
}

function updateTestModeControls() {
  const prerelease = requireElement<HTMLInputElement>('#useLatestPreRelease');
  prerelease.disabled = !requireElement<HTMLInputElement>('#testMode').checked;
  if (prerelease.disabled && prerelease.checked) {
    prerelease.checked = false;
    syncPreReleaseVersionVisibility();
    if (dalamudVersionInitialized) void loadDalamudVersion();
  }
}

function updateWineRuntimeDetails() {
  const runtime = requireElement<HTMLSelectElement>('#wineRuntime');
  if (runtime.selectedIndex < 0) runtime.selectedIndex = 0;

  const { arch, release, details } = runtime.selectedOptions[0].dataset;
  requireElement('#wineRuntimeArchitecture').textContent = arch ?? '';
  requireElement('#wineRuntimeRelease').textContent = release ?? '';
  const description = requireElement('#wineRuntimeDescription');
  const detailsKey = details ?? 'settings.wine.runtime_x86_details';
  description.dataset.i18n = detailsKey;
  description.textContent = i18n.t(detailsKey);

  const isArm64ec = runtime.value === 'ffxiv-wine-11.23-arm64ec';
  requireElement<HTMLInputElement>('#gameModeLoaderEnabled').disabled = isArm64ec;
  const loaderHelp = requireElement('#gameModeLoaderHelp');
  const helpKey = isArm64ec
    ? 'settings.wine.game_mode_loader_arm_help'
    : 'settings.wine.game_mode_loader_help';
  loaderHelp.dataset.i18n = helpKey;
  loaderHelp.textContent = i18n.t(helpKey);
}

/**
 * Initialize Wine Tab
 */
function initWineTab() {
  requireElement('#wineRuntime').addEventListener('change', updateWineRuntimeDetails);
  // MetalFX Factor slider
  const metalFxFactorSlider = requireElement<HTMLInputElement>('#metalFxFactor');
  metalFxFactorSlider.addEventListener('input', () => {
    updateMetalFxFactorValue(parseFloat(metalFxFactorSlider.value));
  });
  
  // HUD scale slider
  const hudScaleSlider = requireElement<HTMLInputElement>('#hudScale');
  hudScaleSlider.addEventListener('input', () => {
    updateHudScaleValue(parseFloat(hudScaleSlider.value));
  });
  
  // MetalFX toggle affects factor slider
  const metalFxEnabled = requireElement<HTMLInputElement>('#metalFxEnabled');
  metalFxEnabled.addEventListener('change', () => {
    metalFxFactorSlider.disabled = !metalFxEnabled.checked;
  });
  
  // Wine tools
  requireElement('#openWineCfgButton').addEventListener('click', () => openWineTool('winecfg'));
  requireElement('#openRegeditButton').addEventListener('click', () => openWineTool('regedit'));
  requireElement('#openCmdButton').addEventListener('click', () => openWineTool('wineconsole'));

  const installDiscordRpcButton = document.getElementById('installDiscordRpcButton');
  const removeDiscordRpcButton = document.getElementById('removeDiscordRpcButton');
  if (installDiscordRpcButton) {
    installDiscordRpcButton.addEventListener('click', installDiscordRpcBridge);
    removeDiscordRpcButton?.addEventListener('click', removeDiscordRpcBridge);
    refreshDiscordRpcStatus();
  }
}

/**
 * Update MetalFX Factor value display
 */
function updateMetalFxFactorValue(value: number) {
  requireElement('#metalFxFactorValue').textContent = `${value.toFixed(1)}x`;
}

/**
 * Update HUD scale value display
 */
function updateHudScaleValue(value: number) {
  requireElement('#hudScaleValue').textContent = `${value.toFixed(1)}x`;
}

/**
 * Show loading overlay with custom text
 */
function showLoadingOverlay(text: string) {
  const overlay = requireElement('#loadingOverlay');
  const loadingText = overlay.querySelector('.loading-text');
  if (loadingText && text) {
    loadingText.textContent = text;
  }
  overlay.style.display = 'flex';
  console.log('[Settings] Loading overlay shown:', text);
}

/**
 * Hide loading overlay
 */
function hideLoadingOverlay() {
  const overlay = requireElement('#loadingOverlay');
  overlay.style.display = 'none';
  console.log('[Settings] Loading overlay hidden');
}

/**
 * Open Wine tool
 */
async function openWineTool(tool: string) {
  try {
    showLoadingOverlay(i18n.t('settings.wine.launching_tool'));
    console.log(`[Settings] Launching Wine tool: ${tool}`);

    await window.xivtc.backend.call(`/api/wine/launch/${tool}`, {
      method: 'POST'
    });

    // 等待5秒让Wine工具窗口显示
    setTimeout(() => {
      hideLoadingOverlay();
    }, 5000);

  } catch (error) {
    console.error(`[Settings] Failed to open ${tool}:`, error);
    hideLoadingOverlay();
    showError(i18n.t('settings.wine.tool_failed', { tool }));
  }
}

function renderDiscordRpcStatus(status: 'installed' | 'not_installed' | 'error') {
  const el = document.getElementById('discordRpcStatusText');
  if (!el) return;

  const key = `settings.discord_rpc.status_${status}`;
  el.dataset.status = status;
  el.dataset.i18n = key;
  el.textContent = i18n.t(key);
}

function updateDiscordRpcButtonStates(installed: boolean) {
  const installButton = document.querySelector<HTMLButtonElement>('#installDiscordRpcButton');
  const removeButton = document.querySelector<HTMLButtonElement>('#removeDiscordRpcButton');
  if (installButton) installButton.disabled = installed;
  if (removeButton) removeButton.disabled = !installed;
}

async function refreshDiscordRpcStatus() {
  if (currentPlatform !== 'darwin') return;

  try {
    const response = await window.xivtc.backend.call('/api/discord-rpc/status', { method: 'GET' });
    if (!response.ok) {
      updateDiscordRpcButtonStates(false);
      renderDiscordRpcStatus('error');
      return;
    }

    const payload = response.data?.success ? response.data.data : response.data;
    const status = payload?.status;
    if (!status) {
      updateDiscordRpcButtonStates(false);
      renderDiscordRpcStatus('error');
      return;
    }

    updateDiscordRpcButtonStates(status.prefixBridgeInstalled);

    renderDiscordRpcStatus(status.prefixBridgeInstalled ? 'installed' : 'not_installed');
  } catch (error) {
    console.error('[Settings] Failed to refresh Discord RPC status:', error);
    updateDiscordRpcButtonStates(false);
    renderDiscordRpcStatus('error');
  }
}

async function installDiscordRpcBridge() {
  try {
    showLoadingOverlay(i18n.t('settings.discord_rpc.installing'));
    const response = await window.xivtc.backend.call('/api/discord-rpc/install', { method: 'POST' });
    if (!response.ok) {
      throw new Error(response.data?.message || response.statusText || 'Install failed');
    }

    await refreshDiscordRpcStatus();
    hideLoadingOverlay();
    showSuccess(i18n.t('settings.discord_rpc.install_success'));
  } catch (error) {
    console.error('[Settings] Failed to install Discord RPC bridge:', error);
    hideLoadingOverlay();
    showError(i18n.t('settings.discord_rpc.install_failed'));
  }
}

async function removeDiscordRpcBridge() {
  try {
    showLoadingOverlay(i18n.t('settings.discord_rpc.removing'));
    const response = await window.xivtc.backend.call('/api/discord-rpc/remove', { method: 'POST' });
    if (!response.ok) {
      throw new Error(response.data?.message || response.statusText || 'Remove failed');
    }

    await refreshDiscordRpcStatus();
    hideLoadingOverlay();
    showSuccess(i18n.t('settings.discord_rpc.remove_success'));
  } catch (error) {
    console.error('[Settings] Failed to remove Discord RPC bridge:', error);
    hideLoadingOverlay();
    showError(i18n.t('settings.discord_rpc.remove_failed'));
  }
}

/**
 * Parse "KEY=VALUE" multiline text into { key: value } dict.
 * Lines without '=' are ignored.
 */
function parseExtraEnvVars(text: string) {
  const result: Record<string, string> = {};
  for (const line of text.split('\n')) {
    const idx = line.indexOf('=');
    if (idx <= 0) continue;
    const key = line.slice(0, idx).trim();
    const value = line.slice(idx + 1).trim();
    if (key) result[key] = value;
  }
  return result;
}

/**
 * Format { key: value } dict into "KEY=VALUE" multiline text.
 */
function formatExtraEnvVars(dict: Record<string, string>) {
  return Object.entries(dict).map(([k, v]) => `${k}=${v}`).join('\n');
}

/**
 * Initialize Wine-XIV Tab (Linux)
 */
function populateProtonGeForm() {
  if (!currentConfig?.protonGe) {
    console.warn('[Settings] ProtonGe config not found');
    return;
  }
  
  const config = currentConfig.protonGe;
  console.log('[Settings] Loading ProtonGe settings:', config);
  
  // Graphics
  requireElement<HTMLInputElement>('#protongeDxvkHudEnabled').checked = config.dxvkHudEnabled || false;
  requireElement<HTMLInputElement>('#protongeMaxFramerate').value = String(config.maxFramerate || 60);
  
  // Performance - GameMode is now disabled by default and hidden from UI
  // document.getElementById('protongeGameModeEnabled').checked = config.gameModeEnabled !== false;
  
  // Advanced
  requireElement<HTMLInputElement>('#protongeEsyncEnabled').checked = config.esyncEnabled !== false; // default true
  requireElement<HTMLInputElement>('#protongeFsyncEnabled').checked = config.fsyncEnabled !== false; // default true
  requireElement<HTMLInputElement>('#protongeWineAlsaSpacialEnabled').checked = config.wineAlsaSpacialEnabled || false;
  requireElement<HTMLInputElement>('#protongeWineAlsaChannels').value = String(config.wineAlsaChannels !== undefined && config.wineAlsaChannels !== null ? config.wineAlsaChannels : '');
  requireElement<HTMLInputElement>('#protongeUseProtonOptiscaler').checked = config.useProtonOptiscaler || false;
  requireElement<HTMLInputElement>('#protongeUseProtonDiscordBridge').checked = config.useProtonDiscordBridge || false;
  requireElement<HTMLInputElement>('#protongeWineDebug').value = config.wineDebug || '';
  requireElement<HTMLTextAreaElement>('#protongeExtraEnvVars').value = formatExtraEnvVars(config.extraEnvironmentVariables || {});
  requireElement<HTMLInputElement>('#protongeLaunchOptions').value = config.launchOptions || '%command%';
}


/**
 * Initialize Dalamud Tab
 */
function initDalamudTab() {
  // Load Dalamud version
  dalamudVersionInitialized = true;
  loadDalamudVersion();
  requireElement('#useLatestPreRelease').addEventListener('change', () => {
    syncPreReleaseVersionVisibility();
    loadDalamudVersion();
  });
}

/**
 * Handle test launch button click
 */
async function handleTestLaunch() {
  const button = requireElement<HTMLButtonElement>('#testLaunchButton');
  const originalText = button.textContent;
  const overlay = requireElement('#gameRunningOverlay');
  let launched = false;
  
  try {
    console.log('[Settings] Test launch requested');
    button.disabled = true;
    button.textContent = i18n.t('settings.general.test_launching') || '啟動中...';
    
    // Show game running overlay
    overlay.style.display = 'flex';
    
    const response = await window.xivtc.backend.call('/api/game/fake-launch', {
      method: 'POST'
    });
    
    if (response.ok && response.data) {
      const { launchId } = await handleApiResponse<GameLaunchResult>(response);
      launched = true;
      const exitResponse = await window.xivtc.backend.call(`/api/game/wait-exit?launchId=${encodeURIComponent(launchId)}`, {
        method: 'GET'
      });
      if (!exitResponse.ok || !exitResponse.data) {
        throw new Error(exitResponse.data?.error?.message || 'Failed to wait for game exit');
      }
      const result = exitResponse.data.success ? exitResponse.data.data : exitResponse.data;
      const exitCode = result.exitCode;
      console.log('[Settings] Game exited with code:', exitCode);
      
      // Check if exit code is abnormal (not 0 or 1)
      if (exitCode !== 0 && exitCode !== 1 && exitCode !== null) {
        void showAlert(i18n.t('settings.general.abnormal_exit', { code: exitCode }), {
          kind: 'warning', title: i18n.t('settings.dalamud.game_exited')
        });
      }
      
    } else {
      const errorMsg = response.data?.error?.message || response.data?.error || 'Unknown error';
      console.error('[Settings] Test launch failed:', errorMsg);
      void showAlert(i18n.t('settings.general.test_failed') + ': ' + errorMsg, { kind: 'error' });
    }
  } catch (error) {
    console.error(launched ? '[Settings] Wait for exit error:' : '[Settings] Test launch exception:', error);
    if (!launched) void showAlert(i18n.t('settings.general.test_failed') + ': ' + (error instanceof Error ? error.message : String(error)), { kind: 'error' });
  } finally {
    overlay.style.display = 'none';
    button.disabled = false;
    button.textContent = originalText;
  }
}

/**
 * Load Dalamud version
 */
async function loadDalamudVersion() {
  const requestId = ++dalamudVersionRequestId;
  for (const id of ['dalamudUpstreamVersion', 'dalamudTcVersion', 'dalamudPreReleaseVersion']) {
    requireElement(`#${id}`).textContent = '—';
  }
  const useLatestPreRelease = requireElement<HTMLInputElement>('#useLatestPreRelease').checked;
  try {
    const response = await window.xivtc.backend.call(`/api/dalamud/status?useLatestPreRelease=${useLatestPreRelease}`);
    if (requestId !== dalamudVersionRequestId) return;
    if (response.ok && response.data && (response.data.success === undefined || response.data.success === true)) {
      const result = response.data.success ? response.data.data : response.data;
      renderDalamudVersion(result);
      return;
    }
    renderDalamudVersion();
  } catch (error) {
    console.error('[Settings] Failed to load Dalamud version:', error);
    if (requestId === dalamudVersionRequestId) renderDalamudVersion();
  }
}

function syncPreReleaseVersionVisibility() {
  requireElement('#dalamudPreReleaseVersionGroup').classList.toggle(
    'hidden',
    !requireElement<HTMLInputElement>('#useLatestPreRelease').checked
  );
}

function renderDalamudVersion(status?: Parameters<typeof getDalamudVersionDisplay>[0]) {
  const version = getDalamudVersionDisplay(status);
  if (version.error) {
    renderDalamudVersionError();
    return;
  }
  const unavailable = i18n.t(version.installed ? 'settings.dalamud.not_available' : 'settings.dalamud.not_installed');
  requireElement('#dalamudUpstreamVersion').textContent = version.installed
    ? version.upstream || i18n.t('settings.dalamud.version_unknown')
    : unavailable;
  requireElement('#dalamudTcVersion').textContent = version.installed
    ? version.tcRevision === null ? i18n.t('settings.dalamud.version_unknown') : `tc.${version.tcRevision}`
    : unavailable;
  requireElement('#dalamudPreReleaseVersion').textContent = version.installed
    ? version.preReleaseRevision === null ? i18n.t('settings.dalamud.none') : `rc.${version.preReleaseRevision}`
    : unavailable;
}

function renderDalamudVersionError() {
  for (const id of ['dalamudUpstreamVersion', 'dalamudTcVersion', 'dalamudPreReleaseVersion']) {
    requireElement(`#${id}`).textContent = i18n.t('settings.dalamud.version_load_failed');
  }
}

/**
 * Initialize About Tab
 */
/**
 * Initialize About Tab
 */
function initAboutTab() {
  // Load version
  loadVersion();
  
  // GitHub link
  requireElement('#githubLink').addEventListener('click', async () => {
    try {
      await window.xivtc.openExternal('https://github.com/PlusoneChiang/XIVTheCalamity');
    } catch (error) {
      console.error('[Settings] Failed to open GitHub:', error);
    }
  });
  
  requireElement('#showLicenseButton').addEventListener('click', showLicense);

  // Handle all external links in the page (e.g., sponsor buttons)
  document.querySelectorAll('a[target="_blank"]').forEach(link => {
    link.addEventListener('click', async (e) => {
      e.preventDefault();
      try {
        await window.xivtc.openExternal((link as HTMLAnchorElement).href);
      } catch (error) {
        console.error('[Settings] Failed to open external link:', error);
      }
    });
  });
}

/**
 * Load version from config
 */
async function loadVersion() {
  try {
    const versionData = await window.xivtc.getVersion();
    requireElement('#appVersion').textContent = versionData.version;
  } catch (error) {
    console.error('[Settings] Failed to load version:', error);
    requireElement('#appVersion').textContent = '0.1.0';
  }
}

/**
 * Show license dialog
 */
function showLicense() {
  void showAlert('GPL v3.0 License\n\nSee LICENSE file for details.');
}

/**
 * Setup event listeners
 */
function setupEventListeners() {
  requireElement('#saveButton').addEventListener('click', saveConfig);
  requireElement('#applyButton').addEventListener('click', applyConfig);
  requireElement('#cancelButton').addEventListener('click', async () => {
    await cleanupUnsavedProfiles();
    window.close();
  });
  
  // Konami Code Dialog buttons
  requireElement('#konamiEnableBtn').addEventListener('click', () => setDalamudEnabled(true));
  requireElement('#konamiDisableBtn').addEventListener('click', () => setDalamudEnabled(false));
  
  // Close Konami Code dialog when clicking overlay background
  requireElement('#konamiCodeOverlay').addEventListener('click', async (e) => {
    if (e.target === e.currentTarget) {
      hideKonamiCodeDialog();
    }
  });

  // Subscribe to config-changed to reload settings when profile or active account changes externally
  window.xivtc.events.on('config-changed', async () => {
    try {
      const response = await window.xivtc.backend.call('/api/config/profiles', { method: 'GET' });
      if (response.ok && response.data) {
        const result = response.data.success ? response.data.data : response.data;
        const latestActive = result.active || 'default';
        
        // If the active profile changed externally, reload config form fields
        if (latestActive !== currentSelectedProfile) {
          console.log(`[Settings] Active profile changed externally to: ${latestActive}. Reloading form...`);
          await loadConfig(latestActive, true);
        }
        
        // Always redraw profile section to update green/gray badges and blue borders
        await initProfileSection();
      }
    } catch (err) {
      console.error('[Settings] Failed to handle config-changed event:', err);
    }
  });
}

let toastTimeout: number | null = null;

/**
 * Show a beautiful, lightweight in-page toast notification with a small icon next to the text,
 * avoiding obtrusive native dialogs with titlebars/program names.
 */
function showToast(message: string, type = 'info') {
  // Find or create toast container
  let toast = document.getElementById('customToast');
  if (!toast) {
    toast = document.createElement('div');
    toast.id = 'customToast';
    toast.className = 'toast-container';
    
    const icon = document.createElement('div');
    icon.id = 'customToastIcon';
    icon.className = 'toast-icon';
    
    const msg = document.createElement('span');
    msg.id = 'customToastMsg';
    msg.className = 'toast-message';
    
    toast.appendChild(icon);
    toast.appendChild(msg);
    document.body.appendChild(toast);
  }
  
  const iconEl = requireElement('#customToastIcon', toast);
  const msgEl = requireElement('#customToastMsg', toast);
  
  // Set message
  msgEl.textContent = message;
  
  // Set icon and style based on type
  if (type === 'error') {
    iconEl.className = 'toast-icon toast-icon-error';
    iconEl.textContent = '✕'; // Small cross
  } else {
    iconEl.className = 'toast-icon toast-icon-info';
    iconEl.textContent = '✓'; // Small checkmark
  }
  
  // Show toast with smooth CSS transition
  toast.classList.add('show');
  
  // Clear any existing active timeout
  if (toastTimeout) {
    clearTimeout(toastTimeout);
  }
  
  // Auto hide after 2.5 seconds
  toastTimeout = setTimeout(() => {
    toast.classList.remove('show');
  }, 2500);
}

/**
 * Show notification
 */
function showNotification(message: string) {
  console.log('[Settings] Notification:', message);
  showToast(message, 'info');
}

/**
 * Show error
 */
function showError(message: string) {
  console.error('[Settings] Error:', message);
  showToast(message, 'error');
}

/**
 * Show success
 */
function showSuccess(message: string) {
  console.log('[Settings] Success:', message);
  showToast(message, 'info');
}

/**
 * Handle Konami Code input
 */
function handleKonamiCodeInput(event: KeyboardEvent) {
  if (konamiCode.isMatching(event.keyCode)) {
    showKonamiCodeDialog();
    konamiCode.reset();
  }
}

/**
 * Show Konami Code dialog
 */
function showKonamiCodeDialog() {
  if (requireElement('#loadingOverlay').style.display === 'flex') return;
  const overlay = document.getElementById('konamiCodeOverlay');
  if (overlay) {
    overlay.style.display = 'flex';
    overlay.classList.remove('hidden');
    console.log('[Settings] Konami Code dialog shown');
  }
}

/**
 * Hide Konami Code dialog
 */
function hideKonamiCodeDialog() {
  const overlay = document.getElementById('konamiCodeOverlay');
  if (overlay) {
    overlay.style.display = 'none';
    overlay.classList.add('hidden');
    console.log('[Settings] Konami Code dialog hidden');
  }
}

async function setDalamudEnabled(enabled: boolean) {
  hideKonamiCodeDialog();
  showLoadingOverlay(i18n.t('settings.applying'));
  try {
    if (!currentConfig || !currentGlobalConfig) throw new Error(i18n.t('settings.load_failed'));
    const wasEnabled = currentConfig.dalamud?.enabled === true;
    const response = await window.xivtc.backend.call('/api/config/dalamud', {
      method: 'PUT',
      body: { enabled }
    });
    const config: AppConfig | undefined = response.data?.data;
    if (!response.ok || !config) throw new Error(response.data?.error?.message || i18n.t('settings.konami.error'));

    currentConfig.dalamud = config.dalamud;
    currentGlobalConfig.showDalamudTab = enabled;
    requireElement<HTMLInputElement>('#dalamudEnabled').checked = enabled;
    updateDalamudTabVisibility();
    if (wasEnabled !== enabled) {
      await window.xivtc.events.send('config-changed', { dalamudEnabledChanged: enabled });
    }
    showSuccess(i18n.t('settings.konami.success'));
  } catch (error) {
    console.error('[Settings] Failed to save Dalamud settings:', error);
    showError((error instanceof Error && error.message) || i18n.t('settings.konami.error'));
  } finally {
    hideLoadingOverlay();
  }
}

/**
 * Show a custom confirmation modal. Returns a Promise that resolves true (confirm) or false (cancel).
 */
function showConfirmModal(title: string, message: string) {
  return new Promise((resolve) => {
    const modal = document.getElementById('confirmProfileApplyModal');
    const titleEl = document.getElementById('confirmProfileApplyTitle');
    const msgEl = document.getElementById('confirmProfileApplyMsg');
    const confirmBtn = document.getElementById('confirmProfileApplyConfirmBtn');
    const cancelBtn = document.getElementById('confirmProfileApplyCancelBtn');
    if (!modal || !titleEl || !msgEl || !confirmBtn || !cancelBtn) {
      // Fallback to native confirm if elements not found
      resolve(window.confirm(message));
      return;
    }
    titleEl.textContent = title;
    msgEl.textContent = message;
    modal.style.display = 'flex';

    const onConfirm = () => {
      modal.style.display = 'none';
      cleanup();
      resolve(true);
    };
    const onCancel = () => {
      modal.style.display = 'none';
      cleanup();
      resolve(false);
    };
    const cleanup = () => {
      confirmBtn.removeEventListener('click', onConfirm);
      cancelBtn.removeEventListener('click', onCancel);
    };
    confirmBtn.addEventListener('click', onConfirm);
    cancelBtn.addEventListener('click', onCancel);
  });
}

/**
 * Initialize Profile Section
 */
async function initProfileSection() {
  const container = document.getElementById('profilesListContainer');
  const addButton = document.getElementById('addProfileButton');
  
  if (!container || !addButton) return;

  // Fetch accounts and active email to display profile bindings
  let accounts: Awaited<ReturnType<typeof getAccountsWithProfiles>> = [];
  let activeEmail: string | null = null;
  try {
    accounts = await getAccountsWithProfiles();
    activeEmail = localStorage.getItem('activeAccountEmail') || await getLastUsedAccount();
  } catch (err) {
    console.error('[Settings] Failed to fetch accounts or active email for profile binding:', err);
  }

  // 1. Fetch current profiles or fallback to default
  let active = 'default';
  try {
    const response = await window.xivtc.backend.call('/api/config/profiles', { method: 'GET' });
    if (response.ok && response.data) {
      const result = response.data.success ? response.data.data : response.data;
      active = result.active || 'default';
      const profilesList: { name: string; description?: string }[] = result.profiles || [];
      localProfiles = profilesList.map(p => p.name);
      currentSelectedProfile = active;
      startupActiveProfile = active;
      
      // Prepopulate profile descriptions map
      profileDescriptions = {};
      profilesList.forEach(p => {
        profileDescriptions[p.name] = p.description || '';
      });
    }
  } catch (err) {
    console.warn('[Settings] Failed to fetch profiles, using default fallback:', err);
  }

  // Setup Edit Description Modal elements
  const editDescModal = document.getElementById('editProfileDescModal');
  const editDescInput = document.querySelector<HTMLInputElement>('#editProfileDescInput');
  const editDescCancelBtn = document.getElementById('editProfileDescCancelBtn');
  const editDescConfirmBtn = document.getElementById('editProfileDescConfirmBtn');
  let editingProfileDescName = '';

  if (editDescCancelBtn && editDescModal) {
    editDescCancelBtn.addEventListener('click', () => {
      editDescModal.style.display = 'none';
    });
  }

  if (editDescConfirmBtn && editDescModal && editDescInput) {
    editDescConfirmBtn.addEventListener('click', async () => {
      const val = editDescInput.value.trim();
      if (editingProfileDescName) {
        // Read, modify, and write description back to backend immediately
        try {
          const getResponse = await window.xivtc.backend.call(`/api/config?profile=${editingProfileDescName}`, { method: 'GET' });
          if (getResponse.ok && getResponse.data) {
            const configData = getResponse.data.success ? getResponse.data.data : getResponse.data;
            if (!configData.launcher) configData.launcher = {};
            configData.launcher.description = val;
            
            const putResponse = await window.xivtc.backend.call(`/api/config?profile=${editingProfileDescName}`, {
              method: 'PUT',
              headers: { 'Content-Type': 'application/json' },
              body: configData
            });
            
            if (putResponse.ok && currentConfig && editingProfileDescName === currentSelectedProfile) {
              if (!currentConfig.launcher) currentConfig.launcher = {};
              currentConfig.launcher.description = val;
            }
          }
        } catch (err) {
          console.error('[Settings] Failed to update description:', err);
        }
      }
      editDescModal.style.display = 'none';
      await initProfileSection();
    });
  }

  const renderProfilesList = () => {
    container.innerHTML = '';
    
    localProfiles.forEach(p => {
      const card = document.createElement('div');
      card.className = `profile-card${p === currentSelectedProfile ? ' active' : ''}`;
      
      const info = document.createElement('div');
      info.className = 'profile-info';
      
      const textContainer = document.createElement('div');
      textContainer.style.display = 'flex';
      textContainer.style.flexDirection = 'column';
      textContainer.style.gap = '2px';
      
      const nameWrapper = document.createElement('div');
      nameWrapper.style.display = 'flex';
      nameWrapper.style.alignItems = 'center';
      nameWrapper.style.gap = '8px';
      nameWrapper.style.flexWrap = 'wrap';
      
      const name = document.createElement('span');
      name.className = 'profile-name';
      name.textContent = p === 'default' ? '預設 (default)' : p;
      nameWrapper.appendChild(name);
      
      // Find accounts bound to this profile
      const boundAccounts = accounts.filter(acc => acc.boundProfile === p);
      const hasCurrentActiveAccount = boundAccounts.some(acc => acc.email === activeEmail);
      
      // If there are no saved accounts in the launcher at all, show the fallback "使用中" badge for active profile
      if (accounts.length === 0 && p === startupActiveProfile) {
        const badge = document.createElement('span');
        badge.className = 'profile-badge badge-active';
        badge.setAttribute('data-i18n', 'settings.profile.active');
        badge.textContent = i18n.t('settings.profile.active') || '使用中';
        nameWrapper.appendChild(badge);
      }
      
      // Render account badges (active is green, others are gray)
      boundAccounts.forEach(acc => {
        const badge = document.createElement('span');
        badge.className = `profile-badge ${acc.email === activeEmail ? 'badge-account-active' : 'badge-account-inactive'}`;
        badge.textContent = acc.email;
        nameWrapper.appendChild(badge);
      });
      
      textContainer.appendChild(nameWrapper);
      
      // Description field under the title
      const desc = document.createElement('span');
      desc.className = 'profile-desc';
      desc.textContent = profileDescriptions[p] || '';
      textContainer.appendChild(desc);
      
      info.appendChild(textContainer);
      card.appendChild(info);
      
      const actions = document.createElement('div');
      actions.className = 'profile-actions';
      
      // Edit Description Button
      const editBtn = document.createElement('button');
      editBtn.type = 'button';
      editBtn.className = 'profile-btn btn-edit';
      editBtn.setAttribute('data-i18n', 'settings.profile.edit_btn');
      editBtn.textContent = i18n.t('settings.profile.edit_btn') || '編輯說明';
      editBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        editingProfileDescName = p;
        if (editDescModal && editDescInput) {
          editDescInput.value = profileDescriptions[p] || '';
          editDescModal.style.display = 'flex';
          editDescInput.focus();
        }
      });
      actions.appendChild(editBtn);

      // Show "Apply" button (disabled if it is the current active profile)
      const useBtn = document.createElement('button');
      useBtn.type = 'button';
      useBtn.className = 'profile-btn btn-use';
      useBtn.setAttribute('data-i18n', 'settings.profile.use');
      useBtn.textContent = i18n.t('settings.profile.use') || '應用';
      
      if (p === currentSelectedProfile) {
        useBtn.disabled = true;
        useBtn.style.opacity = '0.4';
        useBtn.style.cursor = 'not-allowed';
      } else {
        useBtn.addEventListener('click', async (e) => {
          e.stopPropagation();
          e.preventDefault();
          const targetProfile = p;
          
          const confirmTitle = i18n.getLocale() === 'en-US'
            ? `Apply Profile`
            : `應用設定檔`;
          const confirmMsg = i18n.getLocale() === 'en-US'
            ? `Are you sure you want to apply profile "${targetProfile}"?\nUnsaved changes will be discarded.`
            : `確定要應用設定檔「${targetProfile}」嗎？\n未儲存的變更將會捨棄。`;
          
          const confirmed = await showConfirmModal(confirmTitle, confirmMsg);
          if (!confirmed) {
            return;
          }
          
          console.log('[Settings] Applying profile (discard current unsaved changes):', targetProfile);
          
          try {
            showLoadingOverlay(i18n.t('settings.applying'));
            
            // Directly switch to target profile (discard unsaved changes)
            // 直接切換設定檔，放棄當前未儲存的變更
            const switchResponse = await window.xivtc.backend.call('/api/config/profiles/switch', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ name: targetProfile })
            });
            
            if (switchResponse.ok) {
              const oldDalamudEnabled = currentConfig?.dalamud?.enabled || false;
              const oldUseLatestPreRelease = currentConfig?.dalamud?.useLatestPreRelease || false;

              if (activeEmail) await bindProfile(activeEmail, targetProfile);

              // 3. Load target profile settings into UI
              await loadConfig(targetProfile, true); // true to apply theme immediately
              
              const newDalamudEnabled = currentConfig?.dalamud?.enabled || false;
              const newUseLatestPreRelease = currentConfig?.dalamud?.useLatestPreRelease || false;
              const dalamudEnabledChanged = oldDalamudEnabled !== newDalamudEnabled ||
                (newDalamudEnabled && oldUseLatestPreRelease !== newUseLatestPreRelease);

              console.log('[Settings] Notifying login page of profile switch. dalamudEnabledChanged:', dalamudEnabledChanged);
              await window.xivtc.events.send('config-changed', {
                dalamudEnabledChanged: dalamudEnabledChanged ? newDalamudEnabled : undefined
              });

              // Refresh list to update active badges/actions (do NOT close settings window)
              await initProfileSection();
            }
          } catch (err) {
            console.error('[Settings] Failed to switch profile:', err);
            showError((err instanceof Error && err.message) || i18n.t('settings.save_failed'));
          } finally {
            hideLoadingOverlay();
          }
        });
      }
      actions.appendChild(useBtn);
      
      // If not default profile, show "Delete" button
      if (p !== 'default') {
        const deleteBtn = document.createElement('button');
        deleteBtn.type = 'button';
        deleteBtn.className = 'profile-btn btn-delete';
        deleteBtn.setAttribute('data-i18n', 'settings.general.delete_profile');
        deleteBtn.textContent = i18n.t('settings.general.delete_profile') || '刪除';
        deleteBtn.addEventListener('click', async (e) => {
          e.stopPropagation();
          const delTitle = i18n.getLocale() === 'en-US'
            ? `Delete Profile`
            : `刪除設定檔`;
          const confirmMsg = i18n.getLocale() === 'en-US'
            ? `Are you sure you want to delete profile "${p}"?\nThis will erase its dedicated settings.`
            : `確定要刪除設定檔「${p}」嗎？\n這將會清除其專屬設定。`;
          const confirmed = await showConfirmModal(delTitle, confirmMsg);
          if (confirmed) {
            try {
              showLoadingOverlay(i18n.t('settings.applying'));
              
              const response = await window.xivtc.backend.call(`/api/config/profiles/${p}`, { method: 'DELETE' });
              if (response.ok) {
                await unbindProfile(p);
                if (currentSelectedProfile === p) {
                  // Deleted the active profile → switch to default, notify, refresh list (do NOT close)
                  const switchResponse = await window.xivtc.backend.call('/api/config/profiles/switch', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ name: 'default' })
                  });
                  if (switchResponse.ok && activeEmail) await bindProfile(activeEmail, 'default');
                  const oldDalamudEnabled = currentConfig?.dalamud?.enabled || false;
                  const oldUseLatestPreRelease = currentConfig?.dalamud?.useLatestPreRelease || false;
                  await loadConfig('default', true);
                  const newDalamudEnabled = currentConfig?.dalamud?.enabled || false;
                  const newUseLatestPreRelease = currentConfig?.dalamud?.useLatestPreRelease || false;
                  const dalamudEnabledChanged = oldDalamudEnabled !== newDalamudEnabled ||
                    (newDalamudEnabled && oldUseLatestPreRelease !== newUseLatestPreRelease);
                  await window.xivtc.events.send('config-changed', {
                    dalamudEnabledChanged: dalamudEnabledChanged ? newDalamudEnabled : undefined
                  });
                  await initProfileSection();
                } else {
                  // Deleted a non-active profile → just reload list
                  await initProfileSection();
                }
              }
            } catch (err) {
              console.error('[Settings] Failed to delete profile:', err);
              showError((err instanceof Error && err.message) || i18n.t('settings.save_failed'));
            } finally {
              hideLoadingOverlay();
            }
          }
        });
        actions.appendChild(deleteBtn);
      }
      
      card.appendChild(actions);
      container.appendChild(card);
    });
  };

  // 2. Populate list initially
  renderProfilesList();

  // 4. Add profile listener -> show custom modal
  const modal = document.getElementById('addProfileModal');
  const cancelBtn = document.getElementById('addProfileCancelBtn');
  const confirmBtn = document.getElementById('addProfileConfirmBtn');
  const nameInput = document.querySelector<HTMLInputElement>('#newProfileNameInput');
  const descInput = document.querySelector<HTMLInputElement>('#newProfileDescInput');
  const copyCheckbox = document.querySelector<HTMLInputElement>('#copyDefaultSettingsCheckbox');

  addButton.addEventListener('click', () => {
    if (modal && nameInput && descInput && copyCheckbox) {
      nameInput.value = '';
      descInput.value = '';
      copyCheckbox.checked = true;
      modal.style.display = 'flex';
      nameInput.focus();
    }
  });

  if (cancelBtn && modal) {
    cancelBtn.addEventListener('click', () => {
      modal.style.display = 'none';
    });
  }

  if (confirmBtn && modal && nameInput && descInput && copyCheckbox) {
    confirmBtn.addEventListener('click', async () => {
      const name = nameInput.value.trim();
      const description = descInput.value.trim();
      if (!name) {
        void showAlert(i18n.getLocale() === 'en-US' ? "Please enter a profile name" : "請輸入設定檔名稱", { kind: 'warning' });
        return;
      }
      const sanitized = name.replace(/[^a-zA-Z0-9_-]/g, '');
      if (!sanitized || sanitized !== name) {
        void showAlert(i18n.getLocale() === 'en-US' ? "Profile name must only contain alphanumeric characters, hyphens, or underscores" : "設定檔名稱僅限使用英數字、底線或減號", { kind: 'warning' });
        return;
      }
      modal.style.display = 'none';
      
      try {
        showLoadingOverlay(i18n.t('settings.applying'));
        
        // 1. Save current profile and compatibility changes.
        if (!currentGlobalConfig) throw new Error(i18n.t('settings.load_failed'));
        const { wine, protonGe, ...savedGlobal } = currentGlobalConfig;
        await saveFormConfig(currentSelectedProfile, collectFormData(), savedGlobal);
        
        // 2. Create new profile immediately
        const addResponse = await window.xivtc.backend.call('/api/config/profiles', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ name: sanitized, copyDefault: copyCheckbox.checked })
        });
        
        if (addResponse.ok) {
          // 3. Write description if provided
          if (description) {
            const getResponse = await window.xivtc.backend.call(`/api/config?profile=${sanitized}`, { method: 'GET' });
            if (getResponse.ok && getResponse.data) {
              const configData = getResponse.data.success ? getResponse.data.data : getResponse.data;
              if (!configData.launcher) configData.launcher = {};
              configData.launcher.description = description;
              
              await window.xivtc.backend.call(`/api/config?profile=${sanitized}`, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: configData
              });
            }
          }
          
          // 4. Switch persistently to the new profile
          const switchResponse = await window.xivtc.backend.call('/api/config/profiles/switch', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ name: sanitized })
          });
          if (!switchResponse.ok) throw new Error(switchResponse.data?.error?.message || switchResponse.statusText || '切換設定檔失敗');
          if (activeEmail) await bindProfile(activeEmail, sanitized);

          const oldDalamudEnabled = currentConfig?.dalamud?.enabled || false;
          const oldUseLatestPreRelease = currentConfig?.dalamud?.useLatestPreRelease || false;

          // 5. Load the new configuration and update UI
          await loadConfig(sanitized, true);
          
          const newDalamudEnabled = currentConfig?.dalamud?.enabled || false;
          const newUseLatestPreRelease = currentConfig?.dalamud?.useLatestPreRelease || false;
          const dalamudEnabledChanged = oldDalamudEnabled !== newDalamudEnabled ||
            (newDalamudEnabled && oldUseLatestPreRelease !== newUseLatestPreRelease);

          console.log('[Settings] Notifying login page of profile creation switch. dalamudEnabledChanged:', dalamudEnabledChanged);
          await window.xivtc.events.send('config-changed', {
            dalamudEnabledChanged: dalamudEnabledChanged ? newDalamudEnabled : undefined
          });
          
          await initProfileSection();
        }
      } catch (err) {
        console.error('[Settings] Failed to add profile:', err);
        showError((err instanceof Error && err.message) || i18n.t('settings.save_failed'));
      } finally {
        hideLoadingOverlay();
      }
    });
  }
}

/**
 * Cleanup unsaved newly-added profile directories on Cancel
 */
async function cleanupUnsavedProfiles() {
}

// Initialize on load
init();
