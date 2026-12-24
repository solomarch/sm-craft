import { invoke } from "@tauri-apps/api/core";

export interface Instance {
  id: string;
  name: string;
  icon: string;
  group: string;
  mcVersion: string;
  loader: string;
  loaderVersion: string;
  accountId: string | null;
  javaPath: string | null;
  minRamMb: number;
  maxRamMb: number;
  jvmArgs: string;
  windowWidth: number;
  windowHeight: number;
  useNvidiaGpu: boolean;
  notes: string;
  createdAt: number;
  lastPlayed: number | null;
  playTimeSecs: number;
}

export type ServerSoftware = "paper" | "purpur" | "vanilla" | "fabric";

export interface ServerEntry {
  id: string;
  name: string;
  software: string;
  mcVersion: string;
  loaderVersion: string;
  standalone: boolean;
  running: boolean;
  supported: boolean;
}

export interface ServerConfig {
  onlineMode: boolean;
  port: number;
  maxPlayers: number;
  eulaAccepted: boolean;
  motd: string;
  difficulty: string;
  gamemode: string;
  pvp: boolean;
  whitelist: boolean;
  viewDistance: number;
  minRamMb: number;
  maxRamMb: number;
}

export interface ServerAddon {
  filename: string;
  name: string;
  enabled: boolean;
  sizeBytes: number;
}

export interface ServerInternetInfo {
  lanIp: string | null;
  publicIp: string | null;
}

export type ThemeId = "sm-night" | "sm-lunar" | "sm-laby" | "sm-obsidian" | "sm-dusk" | "sm-day";

export interface Settings {
  theme: ThemeId;
  accent: string;
  backgroundImage: string | null;
  backgroundBlur: number;
  gridDensity: "compact" | "comfortable";
  liteMode: boolean;
  groups: string[];
  defaultMinRamMb: number;
  defaultMaxRamMb: number;
  closeOnLaunch: boolean;
  msClientId: string;
  curseforgeApiKey: string;
}

export interface Account {
  id: string;
  username: string;
  uuid: string;
  kind: string;
}

export interface AccountStore {
  accounts: Account[];
  active: string | null;
}

export interface VersionEntry {
  id: string;
  kind: string;
  releaseTime: string;
}

export interface JavaInstall {
  path: string;
  version: string;
  major: number;
  vendor: string;
  arch: string;
  managed: boolean;
}

export interface MapEntry {
  id: string;
  name: string;
  description: string;
  url: string;
  mcVersion: string;
  sizeMb: number;
  sha256: string;
}

export interface Progress {
  task: string;
  stage: string;
  current: number;
  total: number;
}

export interface LogLine {
  instanceId: string;
  level: "info" | "warn" | "error";
  text: string;
}

export interface GameState {
  instanceId: string;
  state: string;
  detail: string;
}

export interface LoaderVersion {
  version: string;
  stable: boolean;
}

export interface SearchHit {
  projectId: string;
  slug: string;
  title: string;
  description: string;
  iconUrl: string | null;
  downloads: number;
  follows: number;
  author: string;
  categories: string[];
  projectType: string;
  dateModified: string;
}

export interface SearchResult {
  hits: SearchHit[];
  offset: number;
  limit: number;
  totalHits: number;
}

export interface MrProject {
  id: string;
  slug: string;
  title: string;
  description: string;
  body: string;
  iconUrl: string | null;
  downloads: number;
  followers: number;
  categories: string[];
  gameVersions: string[];
  loaders: string[];
  sourceUrl: string | null;
  issuesUrl: string | null;
}

export interface MrVersion {
  id: string;
  projectId: string;
  name: string;
  versionNumber: string;
  versionType: string;
  gameVersions: string[];
  loaders: string[];
  datePublished: string;
  downloads: number;
}

export interface PlannedMod {
  projectId: string;
  title: string;
  iconUrl: string | null;
  versionId: string;
  versionNumber: string;
  filename: string;
  isDependency: boolean;
}

export interface ClientModStatus {
  jarFound: boolean;
  supported: boolean;
  installed: boolean;
  reason: string;
}

export interface ModEntry {
  filename: string;
  enabled: boolean;
  size: number;
  sha1: string;
  projectId: string | null;
  versionId: string | null;
  versionNumber: string | null;
  title: string;
  iconUrl: string | null;
  explicit: boolean;
}

export interface ModUpdate {
  filename: string;
  title: string;
  projectId: string;
  fromVersion: string;
  toVersion: string;
  toVersionId: string;
}

export interface FpsReport {
  installed: PlannedMod[];
  skipped: string[];
}

export interface Hardware {
  ramMb: number;
  threads: number;
  gpu: string;
  discreteGpu: boolean;
}

export interface SystemReport {
  os: string;
  architecture: string;
  processor: string;
  physicalCores: number;
  graphicsDrivers: string;
  hardware: Hardware;
  availableRamMb: number;
  freeDiskMb: number | null;
  java: JavaInstall[];
  diagnoses: string[];
}

export interface BoostPlan {
  tier: string;
  recommended: string;
  hardware: Hardware;
  minRamMb: number;
  maxRamMb: number;
  jvmArgs: string;
  options: [string, string][];
  renderDistance: number;
  simulationDistance: number;
  alreadyBoosted: boolean;
}

export interface BoostReport {
  plan: BoostPlan;
  mods: FpsReport | null;
  notes: string[];
}

export interface SearchArgs {
  query: string;
  projectType: "mod" | "modpack" | "plugin";
  mcVersion?: string | null;
  loader?: string | null;
  categories: string[];
  sort: string;
  offset: number;
  limit: number;
}

export interface DeviceCode {
  deviceCode: string;
  userCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
}

export interface DriveInfo {
  path: string;
  free: number;
  total: number;
  system: boolean;
}
export interface StorageInfo {
  current: string;
  defaultPath: string;
  firstRun: boolean;
  warning: string | null;
  drives: DriveInfo[];
}
export interface UsageItem {
  name: string;
  bytes: number;
}
export interface TargetPreview {
  target: string;
  freeBytes: number;
  error: string | null;
}

export interface LogFile {
  name: string;
  kind: "launcher" | "game" | "crash";
  size: number;
  modified: number;
}

export interface UpdateInfo {
  available: boolean;
  current: string;
  latest: string;
  pageUrl: string;
  downloadUrl: string;
  notes: string;
}

export interface UpdateInstallResult {
  applied: boolean;
  restartRequired: boolean;
  message: string;
  fallbackUrl: string | null;
}

export interface FoundInstance {
  key: string;
  launcher: string;
  name: string;
  gameDir: string;
  mcVersion: string;
  loader: string;
  loaderVersion: string;
  mods: number;
  worlds: number;
  hasOptions: boolean;
  hasServers: boolean;
  hasPacks: boolean;
  already: boolean;
  note: string;
}

export interface ImportOpts {
  mods: boolean;
  settings: boolean;
  servers: boolean;
  packs: boolean;
  worlds: boolean;
  screenshots: boolean;
}

export interface SkinInfo {
  dataUrl: string;
  slim: boolean;
}
export interface NewsItem {
  title: string;
  version: string;
  kind: string;
  date: string;
}
export interface DayPlay {
  date: string;
  secs: number;
}
export interface Shot {
  path: string;
  name: string;
  instance: string;
  modified: number;
}

export interface MigratingMod {
  filename: string;
  title: string;
  projectId: string;
  fromVersion: string;
  toVersionId: string;
  toVersionNumber: string;
  toFilename: string;
  url: string;
  sha1: string | null;
  sha512: string | null;
  size: number;
  enabled: boolean;
  explicit: boolean;
  iconUrl: string | null;
}

export interface IncompatibleMod {
  filename: string;
  title: string;
  reason: string;
}

export interface VersionMigrationPlan {
  targetMcVersion: string;
  targetLoader: string;
  compatible: MigratingMod[];
  incompatible: IncompatibleMod[];
}

export const api = {
  listServers: () => invoke<ServerEntry[]>("list_servers"),
  serverSoftwareVersions: (software: ServerSoftware) => invoke<string[]>("server_software_versions", { software }),
  createServer: (name: string, software: ServerSoftware, mcVersion: string) =>
    invoke<ServerEntry>("create_server", { name, software, mcVersion }),
  deleteServer: (id: string) => invoke<void>("delete_server", { id }),
  serverConfig: (id: string) => invoke<ServerConfig>("server_config", { id }),
  saveServerConfig: (id: string, config: ServerConfig) => invoke<void>("save_server_config", { id, config }),
  startServer: (id: string) => invoke<void>("start_server", { id }),
  stopServer: (id: string) => invoke<boolean>("stop_server", { id }),
  sendServerCommand: (id: string, command: string) => invoke<void>("send_server_command", { id, command }),
  serverRunning: (id: string) => invoke<boolean>("server_running", { id }),
  serverInternetInfo: () => invoke<ServerInternetInfo>("server_internet_info"),
  openServerFolder: (id: string) => invoke<void>("open_server_folder", { id }),
  listServerAddons: (id: string) => invoke<[string, ServerAddon[]]>("list_server_addons", { id }),
  toggleServerAddon: (id: string, filename: string, enabled: boolean) =>
    invoke<void>("toggle_server_addon", { id, filename, enabled }),
  deleteServerAddon: (id: string, filename: string) => invoke<void>("delete_server_addon", { id, filename }),
  installServerAddon: (id: string, projectId: string) => invoke<string>("install_server_addon", { id, projectId }),
  openServerAddonsFolder: (id: string, folder: string) => invoke<void>("open_server_addons_folder", { id, folder }),
  readServerProperties: (id: string) => invoke<string>("read_server_properties", { id }),
  saveServerProperties: (id: string, content: string) => invoke<void>("save_server_properties", { id, content }),
  systemScan: () => invoke<SystemReport>("system_scan"),
  accountSkin: (uuid: string, kind: string) => invoke<SkinInfo>("account_skin", { uuid, kind }),
  minecraftNews: () => invoke<NewsItem[]>("minecraft_news"),
  playtimeWeek: () => invoke<DayPlay[]>("playtime_week"),
  listScreenshots: () => invoke<Shot[]>("list_screenshots"),
  readScreenshot: (path: string) => invoke<string>("read_screenshot", { path }),
  mapsOnline: () => invoke<MapEntry[]>("maps_online"),
  mapsInstalled: (id: string) => invoke<string[]>("maps_installed", { id }),
  mapInstallUrl: (id: string, url: string, name: string, sha256: string) =>
    invoke<string>("map_install_url", { id, url, name, sha256 }),
  mapInstallPath: (id: string, path: string) => invoke<string>("map_install_path", { id, path }),
  mapRemove: (id: string, name: string) => invoke<void>("map_remove", { id, name }),
  scanInstances: () => invoke<FoundInstance[]>("scan_instances"),
  importFoundInstance: (found: FoundInstance, opts: ImportOpts) =>
    invoke<Instance>("import_found_instance", { found, opts }),
  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  applyUpdate: () => invoke<UpdateInstallResult>("apply_update"),
  openUpdatePage: (url: string) => invoke<void>("open_update_page", { url }),
  msBeginLogin: () => invoke<DeviceCode>("ms_begin_login"),
  msFinishLogin: (device: DeviceCode) => invoke<AccountStore>("ms_finish_login", { device }),
  msCancelLogin: () => invoke<void>("ms_cancel_login"),
  msVerify: (id: string) => invoke<string>("ms_verify", { id }),
  openLoginPage: (url: string) => invoke<void>("open_login_page", { url }),
  storageInfo: () => invoke<StorageInfo>("storage_info"),
  storageUsage: () => invoke<UsageItem[]>("storage_usage"),
  storagePreview: (path: string) => invoke<TargetPreview>("storage_preview", { path }),
  storageMove: (path: string) => invoke<string>("storage_move", { path }),
  quitApp: () => invoke<void>("quit_app"),
  listLogFiles: (id: string) => invoke<LogFile[]>("list_log_files", { id }),
  readLogFile: (id: string, kind: string, name: string) => invoke<string>("read_log_file", { id, kind, name }),
  listLoaderVersions: (loader: string, mcVersion: string) =>
    invoke<LoaderVersion[]>("list_loader_versions", { loader, mcVersion }),
  createInstanceWithLoader: (
    name: string,
    mcVersion: string,
    group: string,
    loader: string,
    loaderVersion: string,
  ) => invoke<Instance>("create_instance_with_loader", { name, mcVersion, group, loader, loaderVersion }),
  changeLoader: (id: string, loader: string, loaderVersion: string) =>
    invoke<Instance>("change_loader", { id, loader, loaderVersion }),
  planVersionChange: (id: string, mcVersion: string, loader: string) =>
    invoke<VersionMigrationPlan>("plan_version_change", { id, mcVersion, loader }),
  applyVersionChange: (
    id: string,
    mcVersion: string,
    loader: string,
    loaderVersion: string,
    plan: VersionMigrationPlan | null,
    asCopy?: boolean,
  ) => invoke<Instance>("apply_version_change", { id, mcVersion, loader, loaderVersion, plan, asCopy: asCopy ?? false }),
  modrinthSearch: (a: SearchArgs) =>
    invoke<SearchResult>("modrinth_search", {
      query: a.query,
      projectType: a.projectType,
      mcVersion: a.mcVersion ?? null,
      loader: a.loader ?? null,
      categories: a.categories,
      sort: a.sort,
      offset: a.offset,
      limit: a.limit,
    }),
  modrinthProject: (projectId: string) => invoke<MrProject>("modrinth_project", { projectId }),
  modrinthVersions: (projectId: string, loaders: string[], mcVersion?: string | null) =>
    invoke<MrVersion[]>("modrinth_versions", { projectId, loaders, mcVersion: mcVersion ?? null }),
  curseforgeSearch: (a: SearchArgs) =>
    invoke<SearchResult>("curseforge_search", {
      query: a.query,
      projectType: a.projectType,
      mcVersion: a.mcVersion ?? null,
      loader: a.loader ?? null,
      categories: a.categories,
      sort: a.sort,
      offset: a.offset,
      limit: a.limit,
    }),
  curseforgeProject: (projectId: string) => invoke<MrProject>("curseforge_project", { projectId }),
  curseforgeVersions: (projectId: string, loaders: string[], mcVersion?: string | null) =>
    invoke<MrVersion[]>("curseforge_versions", { projectId, loaders, mcVersion: mcVersion ?? null }),
  curseforgeInstallModpack: (projectId: string, versionId: string | null, name: string | null, group: string) =>
    invoke<Instance>("curseforge_install_modpack", { projectId, versionId, name, group }),
  curseforgePlanModInstall: (id: string, projectId: string) =>
    invoke<PlannedMod[]>("curseforge_plan_mod_install", { id, projectId }),
  curseforgeInstallMod: (id: string, projectId: string) =>
    invoke<PlannedMod[]>("curseforge_install_mod", { id, projectId }),
  importModpackFile: (path: string, name: string | null, group: string) =>
    invoke<Instance>("import_modpack_file", { path, name, group }),
  installModpack: (projectId: string, versionId: string | null, name: string | null, group: string) =>
    invoke<Instance>("install_modpack", { projectId, versionId, name, group }),
  msHasBuiltin: () => invoke<boolean>("ms_has_builtin"),
  clientModStatus: (id: string) => invoke<ClientModStatus>("client_mod_status", { id }),
  clientModInstall: (id: string) => invoke<void>("client_mod_install", { id }),
  clientModRemove: (id: string) => invoke<void>("client_mod_remove", { id }),
  listMods: (id: string) => invoke<ModEntry[]>("list_mods", { id }),
  planModInstall: (id: string, projectId: string) => invoke<PlannedMod[]>("plan_mod_install", { id, projectId }),
  installMod: (id: string, projectId: string) => invoke<PlannedMod[]>("install_mod", { id, projectId }),
  boosterPlan: (id: string, tier: string | null) => invoke<BoostPlan>("booster_plan", { id, tier }),
  boosterApply: (id: string, tier: string | null) => invoke<BoostReport>("booster_apply", { id, tier }),
  boosterUndo: (id: string) => invoke<void>("booster_undo", { id }),
  installFpsPack: (id: string) => invoke<FpsReport>("install_fps_pack", { id }),
  setModEnabled: (id: string, filename: string, enabled: boolean) =>
    invoke<void>("set_mod_enabled", { id, filename, enabled }),
  removeMod: (id: string, filename: string) => invoke<void>("remove_mod", { id, filename }),
  checkModUpdates: (id: string) => invoke<ModUpdate[]>("check_mod_updates", { id }),
  updateMod: (id: string, filename: string, toVersionId: string) =>
    invoke<void>("update_mod", { id, filename, toVersionId }),

  listInstances: () => invoke<Instance[]>("list_instances"),
  createInstance: (name: string, mcVersion: string, group: string) =>
    invoke<Instance>("create_instance", { name, mcVersion, group }),
  updateInstance: (instance: Instance) => invoke<void>("update_instance", { instance }),
  deleteInstance: (id: string) => invoke<void>("delete_instance", { id }),
  listVersions: () => invoke<VersionEntry[]>("list_versions"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  listAccounts: () => invoke<AccountStore>("list_accounts"),
  addOfflineAccount: (username: string) => invoke<AccountStore>("add_offline_account", { username }),
  setActiveAccount: (id: string) => invoke<AccountStore>("set_active_account", { id }),
  removeAccount: (id: string) => invoke<AccountStore>("remove_account", { id }),
  detectJava: () => invoke<JavaInstall[]>("detect_java"),
  installJava: (major: number) => invoke<JavaInstall>("install_java", { major }),
  launchInstance: (id: string) => invoke<void>("launch_instance", { id }),
  killInstance: (id: string) => invoke<boolean>("kill_instance", { id }),
  runningInstances: () => invoke<string[]>("running_instances"),
  openInstanceFolder: (id: string) => invoke<void>("open_instance_folder", { id }),
  openInstanceSubfolder: (id: string, kind: string) =>
    invoke<void>("open_instance_subfolder", { id, kind }),
  openDataFolder: () => invoke<void>("open_data_folder"),
};

export function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}
