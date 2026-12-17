export type GameConfig = {
  gamePath?: string;
  gameSetupDeferred?: boolean;
  region?: string;
};

export type GameLaunchResult = {
  processId: number;
  launchId: string;
};

export type LauncherConfig = {
  developmentMode?: boolean;
  language?: string;
  encryptedArguments?: boolean;
  exitWithGame?: boolean;
  nonZeroExitError?: boolean;
  showDalamudTab?: boolean;
  enablePreRelease?: boolean;
  theme?: string;
  description?: string;
};

export type WineConfig = {
  runtime?: string;
  metalFxSpatialEnabled?: boolean;
  metalFxSpatialFactor?: number;
  metal3PerformanceOverlay?: boolean;
  hudScale?: number;
  nativeResolution?: boolean;
  gameModeLoaderEnabled?: boolean;
  maxFramerate?: number;
  msync?: boolean;
  wineDebug?: string;
  useHomeAlias?: boolean;
  leftOptionIsAlt?: boolean;
  rightOptionIsAlt?: boolean;
  leftCommandIsCtrl?: boolean;
  rightCommandIsCtrl?: boolean;
  fsyncEnabled?: boolean;
};

export type ProtonGeConfig = {
  dxvkHudEnabled?: boolean;
  maxFramerate?: number;
  esyncEnabled?: boolean;
  fsyncEnabled?: boolean;
  gameModeEnabled?: boolean;
  wineDebug?: string;
  extraEnvironmentVariables?: Record<string, string>;
  wineAlsaSpacialEnabled?: boolean;
  wineAlsaChannels?: number | null;
  useProtonOptiscaler?: boolean;
  useProtonDiscordBridge?: boolean;
  launchOptions?: string;
};

export type DalamudConfig = {
  enabled?: boolean;
  injectDelay?: number;
  safeMode?: boolean;
  pluginRepoUrl?: string;
  useEntryPoint?: boolean;
  useLatestPreRelease?: boolean;
};

export type GlobalConfig = {
  gamePath?: string;
  gameSetupDeferred?: boolean;
  developmentMode?: boolean;
  enablePreRelease?: boolean;
  showDalamudTab?: boolean;
  wine?: WineConfig | null;
  protonGe?: ProtonGeConfig | null;
};

export type AppConfig = {
  game?: GameConfig;
  launcher?: LauncherConfig;
  wine?: WineConfig | null;
  protonGe?: ProtonGeConfig | null;
  dalamud?: DalamudConfig;
};

export type ConfigChanged = {
  gamePathChanged?: boolean;
  wineRuntimePending?: boolean;
  newGamePath?: string;
  dalamudEnabledChanged?: boolean;
};

export type LoginData = { sessionId: string; subscriptionType: number; remain: number };
