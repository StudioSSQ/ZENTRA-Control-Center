export type SectionId = 'overview' | 'clients' | 'providers' | 'activity' | 'settings';

export type ActivityKind = 'info' | 'success' | 'warning' | 'danger';

// Core Fatia 5b: provedor persistido em providers.json. Visao publica para a UI;
// nunca inclui o blob DPAPI nem o texto puro da credencial.
export interface ProviderView {
  id: string;
  name: string;
  baseUrl: string;
  enabled: boolean;
  order: number;
  modelAliases: Record<string, string>;
  hasCredential: boolean;
  createdAt: string;
  updatedAt: string;
}

// Entrada de criacao/edicao de provedor (nome + URL base + aliases de modelo).
export interface ProviderInput {
  name: string;
  baseUrl: string;
  modelAliases: Record<string, string>;
}

// Core Fatia 6: resultado sanitizado do teste de conexao de um provedor.
export interface TestConnectionResult {
  ok: boolean;
  status: number | null;
  error: string | null;
  modelsCount: number | null;
  modelsSample: string[] | null;
}

// Core Fatia 5c: estado do Core e token mascarado para o painel Roteamento.
export type CoreStateName = 'stopped' | 'running' | 'error';

export interface CoreStatusView {
  state: CoreStateName;
  addr: string | null;
  error: string | null;
  enabled: boolean;
  port: number;
}

// Apenas a forma mascarada (4 primeiros + "…" + 4 ultimos): nunca o token completo.
export interface CoreTokenView {
  masked: string;
}

export interface PrototypeInfo {
  product: string;
  version: string;
  semver: string;
  mode: string;
  architecture: string;
  network: boolean;
}

export interface ClientCapabilities {
  readSessions: boolean;
  streamEvents: boolean;
  sendMessages: boolean;
  switchModel: boolean;
  exportHistory: boolean;
  restoreSessions: boolean;
}

export interface ConnectionMethod {
  method: string;
  transport: string;
  priority: number;
  status: string;
}

export interface ClientManifest {
  manifestVersion: number;
  id: string;
  displayName: string;
  publisher: string;
  supportedOs: string[];
  authMethods: string[];
  connectionMethods: ConnectionMethod[];
  configFormats: string[];
  capabilities: ClientCapabilities;
  limitations: string[];
  docs: string[];
  adapter: { probe: string };
}

export interface ConnectedClient {
  manifest: ClientManifest;
  manifestOrigin: string;
  manifestSourcePath: string | null;
  detected: boolean;
  installPath: string | null;
  version: string | null;
  versionSource: string | null;
  processRunning: boolean;
  processIds: number[];
  listeningPorts: number[];
  configPaths: string[];
  dataPaths: string[];
  statusSteps: string[];
}

export interface ClientInventory {
  clients: ConnectedClient[];
  scannedAtMs: number;
  scanMethods: string[];
  warnings: string[];
}

export interface ConnectionVerification {
  clientId: string;
  supported: boolean;
  verified: boolean;
  detail: string;
  method: string;
  sessionsVisible: number | null;
  checkedAtMs: number;
}

export interface OpenCodeSessionMeta {
  id: string;
  title: string;
  createdAtMs: number | null;
  updatedAtMs: number | null;
  providerId: string | null;
  modelId: string | null;
}

export interface OpenCodeSessionList {
  sessions: OpenCodeSessionMeta[];
  returned: number;
  checkedAtMs: number;
}

export interface ClientImportResult {
  id: string;
  displayName: string;
  fileName: string;
  relativePath: string;
  manifestCount: number;
  warnings: string[];
}

export interface CreateClientManifestInput {
  name: string;
  configPath?: string | null;
  serverUrl?: string | null;
}

// ---------------------------------------------------------------------------
// Configurações
// ---------------------------------------------------------------------------

export type SettingsCategoryId =
  | 'general'
  | 'appearance'
  | 'data'
  | 'providers'
  | 'apps'
  | 'routing'
  | 'diagnostics'
  | 'updates'
  | 'about';

export type Language = 'pt-BR' | 'en';

export interface GeneralSettings {
  schemaVersion: number;
  language: Language | string;
  showTooltips: boolean;
  closeBehavior: string;
  diagnosticsEnabled: boolean;
  diagnosticsLevel: string;
  onboardingCompleted: boolean;
  termsAcceptedVersion: string;
  lastSeenVersion: string;
  migrationBackupCompleted: boolean;
  whatsNewDisabled: boolean;
}

export interface OnboardingState {
  appVersion: string;
  termsVersion: string;
  termsAccepted: boolean;
  onboardingCompleted: boolean;
  lastSeenVersion: string;
  whatsNewDisabled: boolean;
  legacyDetected: boolean;
  legacyPath: string;
  legacyItems: string[];
  previewMode: string;
  preview: boolean;
  dataDir: string;
}

export interface OnboardingApplyRequest {
  general: GeneralSettings;
  appearance: AppearanceSettings;
  dataDir: string | null;
  startupWithWindows: boolean;
}

export type SplashKind = 'new' | 'update' | 'migration' | 'normal';

export interface SplashContext {
  kind: SplashKind;
  previousVersion: string | null;
  migrationPath: string | null;
  preview: boolean;
  skip: boolean;
}

export interface SplashStepResult {
  step: string;
  status: 'ok' | 'failed';
  message: string;
  detail: string;
  durationMs: number;
}

export interface AppearanceSettings {
  schemaVersion: number;
  theme: string;
  accentColor: string;
}

export interface StartupStatus {
  supported: boolean;
  uiRegistered: boolean;
  entryName: string;
  command: string;
  coreStartupSupported: boolean;
  desktopShortcutSupported: boolean;
  detail: string;
}

export interface StorageEntry {
  key: string;
  relativePath: string;
  exists: boolean;
  bytes: number;
}

export interface StorageInfo {
  root: string;
  exists: boolean;
  accessState: string;
  accessDetail: string;
  totalBytes: number;
  entries: StorageEntry[];
  logFileBytes: number;
  logEnabled: boolean;
  backupCount: number;
  backupsDir: string;
  logsDir: string;
  exportsDir: string;
  manifestsDir: string;
}

export interface SettingsBundle {
  appVersion: string;
  general: GeneralSettings;
  appearance: AppearanceSettings;
  startup: StartupStatus;
  storage: StorageInfo;
  warnings: string[];
}

export interface LegalDocument {
  id: string;
  title: string;
  updatedAt: string;
  content: string;
}

// ---------------------------------------------------------------------------
// Backups
// ---------------------------------------------------------------------------

export interface BackupCategorySummary {
  id: string;
  label: string;
  description: string;
  itemCount: number;
  bytes: number;
}

export interface BackupResult {
  fileName: string;
  path: string;
  sizeBytes: number;
  createdAt: string;
  digest: string;
  categories: BackupCategorySummary[];
}

export interface BackupListItem {
  fileName: string;
  sizeBytes: number;
  modifiedAtMs: number;
}

export interface InspectionCategory {
  id: string;
  label: string;
  description: string;
  itemCount: number;
  bytes: number;
  currentItemCount: number;
  currentExists: boolean;
  conflict: boolean;
}

export interface BackupInspection {
  fileName: string;
  sizeBytes: number;
  valid: boolean;
  integrityOk: boolean;
  error: string | null;
  format: string;
  formatVersion: number;
  createdAt: string;
  appVersion: string;
  encrypted: boolean;
  encryptionMethod: string;
  containsCredentials: boolean;
  storedDigest: string;
  computedDigest: string;
  warnings: string[];
  categories: InspectionCategory[];
}

export interface RestoredCategory {
  id: string;
  label: string;
  filesWritten: number;
  itemsInBackup: number;
}

export interface RestoreResult {
  fileName: string;
  restored: RestoredCategory[];
  filesWritten: number;
  safetyBackup: string;
  warnings: string[];
}

// ---------------------------------------------------------------------------
// Diagnóstico
// ---------------------------------------------------------------------------

export interface LogEntry {
  timestamp: string;
  timestampMs: number;
  level: string;
  component: string;
  category: string;
  operation: string;
  traceId: string;
  requestId: string | null;
  result: string;
  durationMs: number | null;
  httpStatus: number | null;
  errorCode: string | null;
  cause: string | null;
  causeKind: string;
  attempts: number | null;
  fallback: string | null;
  correctiveAction: string | null;
  detail: string;
}

export interface LogsView {
  enabled: boolean;
  level: string;
  filePath: string;
  exists: boolean;
  fileBytes: number;
  totalEntries: number;
  malformedLines: number;
  entries: LogEntry[];
}

export interface HealthCheck {
  id: string;
  group: string;
  label: string;
  status: string;
  fact: string;
  hypothesis: string | null;
  causeKind: string;
  repairId: string | null;
  repairLabel: string | null;
  durationMs: number;
}

export interface HealthSummary {
  total: number;
  ok: number;
  warn: number;
  error: number;
  info: number;
}

export interface HealthReport {
  checkedAt: string;
  checkedAtMs: number;
  durationMs: number;
  checks: HealthCheck[];
  summary: HealthSummary;
}

export interface RepairResult {
  issueId: string;
  applied: boolean;
  message: string;
  safetyFile: string | null;
}

export interface ExportResult {
  fileName: string;
  path: string;
  sizeBytes: number;
  generatedAt: string;
}
