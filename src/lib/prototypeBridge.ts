import type {
  AppearanceSettings,
  BackupInspection,
  BackupListItem,
  BackupResult,
  ClientImportResult,
  ClientInventory,
  ConnectionVerification,
  CreateClientManifestInput,
  ExportResult,
  GeneralSettings,
  HealthReport,
  LegalDocument,
  LogsView,
  OnboardingApplyRequest,
  OnboardingState,
  CoreStatusView,
  CoreTokenView,
  OpenCodeSessionList,
  PrototypeInfo,
  ProviderInput,
  ProviderView,
  RepairResult,
  RestoreResult,
  SettingsBundle,
  SplashContext,
  SplashKind,
  SplashStepResult,
  StartupStatus,
  StorageInfo,
  TestConnectionResult,
} from '../types';

// Resultado padrao de uma chamada nativa. Em previa web (vite) devolve ok=false
// com uma mensagem clara, sem gerar erro nao tratado.
export type NativeResult<T> = { ok: true; data: T } | { ok: false; error: string };

export async function callNative<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<NativeResult<T>> {
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const data = await invoke<T>(command, args);
    return { ok: true, data };
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : error instanceof Error
          ? error.message
          : 'Falha desconhecida na chamada nativa.';
    return { ok: false, error: message };
  }
}

// Le metadados estaticos da camada Rust quando o app roda dentro do Tauri.
// Em uma previa web (vite dev/preview) devolve null sem gerar erro.
export async function loadPrototypeInfo(): Promise<PrototypeInfo | null> {
  const result = await callNative<PrototypeInfo>('prototype_info');
  return result.ok ? result.data : null;
}

// Executa a deteccao real de aplicativos instalados na camada Rust.
// Em previa web devolve null (a deteccao depende do sistema operacional).
export async function loadClientInventory(): Promise<ClientInventory | null> {
  const result = await callNative<ClientInventory>('client_inventory');
  return result.ok ? result.data : null;
}

export async function verifyClientConnection(
  clientId: string,
): Promise<ConnectionVerification | null> {
  const result = await callNative<ConnectionVerification>('verify_client_connection', { clientId });
  return result.ok ? result.data : null;
}

// Lista apenas metadados de sessoes do OpenCode via API HTTP local autenticada.
// Em previa web (sem camada nativa) devolve erro tratado, sem lancar excecao.
export function listOpenCodeSessions(limit = 20): Promise<NativeResult<OpenCodeSessionList>> {
  return callNative<OpenCodeSessionList>('opencode_list_sessions', { limit });
}

// Abre o seletor nativo de arquivos (plugin-dialog) e devolve o caminho escolhido.
// Cancelar devolve ok=true com data=null; previa web ou erro devolve ok=false.
export async function pickClientManifestFile(): Promise<NativeResult<string | null>> {
  try {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const selected = await open({
      title: 'Selecionar arquivo de cliente (.json)',
      multiple: false,
      directory: false,
      filters: [{ name: 'Arquivo de cliente (.json)', extensions: ['json'] }],
    });
    return { ok: true, data: typeof selected === 'string' ? selected : null };
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : error instanceof Error
          ? error.message
          : 'Seletor de arquivos indisponivel fora do aplicativo nativo.';
    return { ok: false, error: message };
  }
}

// Valida e grava o manifesto escolhido em <pasta de dados>/manifests/<id>.client.json.
export function importClientManifest(sourcePath: string): Promise<NativeResult<ClientImportResult>> {
  return callNative<ClientImportResult>('import_client_manifest', { sourcePath });
}

// Cria um manifesto de cliente a partir do formulario (nome, configuracao e URL local)
// e grava em <pasta de dados>/manifests/<id>.client.json.
export function createClientManifest(
  input: CreateClientManifestInput,
): Promise<NativeResult<ClientImportResult>> {
  return callNative<ClientImportResult>('create_client_manifest', { input });
}

// ---------------------------------------------------------------------------
// Configuracoes
// ---------------------------------------------------------------------------

export function loadSettingsBundle(): Promise<NativeResult<SettingsBundle>> {
  return callNative<SettingsBundle>('settings_load');
}

export function saveSettings(
  general: GeneralSettings,
  appearance: AppearanceSettings,
): Promise<NativeResult<SettingsBundle>> {
  return callNative<SettingsBundle>('settings_save', { general, appearance });
}

export function setUiStartup(enabled: boolean): Promise<NativeResult<StartupStatus>> {
  return callNative<StartupStatus>('startup_set_ui', { enabled });
}

export function createDesktopShortcut(): Promise<NativeResult<string>> {
  return callNative<string>('create_desktop_shortcut');
}

export function loadStorageInfo(): Promise<NativeResult<StorageInfo>> {
  return callNative<StorageInfo>('storage_info');
}

export function openDataFolder(kind = 'data'): Promise<NativeResult<string>> {
  return callNative<string>('open_data_folder', { kind });
}

export function loadLegalDocument(doc: string, language?: string): Promise<NativeResult<LegalDocument>> {
  return callNative<LegalDocument>('legal_document', { doc, language });
}

// ---------------------------------------------------------------------------
// Splash de carregamento (instalacao nova, atualizacao e migracao)
// ---------------------------------------------------------------------------

export function loadSplashContext(): Promise<NativeResult<SplashContext>> {
  return callNative<SplashContext>('splash_context');
}

export function runSplashStep(
  kind: SplashKind,
  step: string,
): Promise<NativeResult<SplashStepResult>> {
  return callNative<SplashStepResult>('splash_step', { kind, step });
}

// ---------------------------------------------------------------------------
// Onboarding, termos 2.0, migracao e novidades
// ---------------------------------------------------------------------------

export function loadOnboardingState(): Promise<NativeResult<OnboardingState>> {
  return callNative<OnboardingState>('onboarding_state');
}

export function applyOnboarding(
  request: OnboardingApplyRequest,
): Promise<NativeResult<SettingsBundle>> {
  return callNative<SettingsBundle>('onboarding_apply', { request });
}

export function dismissWhatsNew(
  disabled: boolean,
): Promise<NativeResult<SettingsBundle>> {
  return callNative<SettingsBundle>('whats_new_dismiss', { disabled });
}

export function setOnboardingCompleted(
  completed: boolean,
): Promise<NativeResult<SettingsBundle>> {
  return callNative<SettingsBundle>('onboarding_set_completed', { completed });
}

export function pickDataFolder(initial?: string): Promise<NativeResult<string | null>> {
  return callNative<string | null>('pick_data_folder', { initial: initial ?? null });
}

export function setDataFolder(path: string): Promise<NativeResult<SettingsBundle>> {
  return callNative<SettingsBundle>('data_folder_set', { path });
}

export function exitApp(): Promise<NativeResult<null>> {
  return callNative<null>('app_exit');
}

// ---------------------------------------------------------------------------
// Provedores do Core (providers.json via zcore::providers)
// ---------------------------------------------------------------------------

export function listProviders(): Promise<NativeResult<ProviderView[]>> {
  return callNative<ProviderView[]>('providers_list');
}

export function addProvider(input: ProviderInput): Promise<NativeResult<ProviderView>> {
  return callNative<ProviderView>('providers_add', { input });
}

export function updateProvider(
  id: string,
  input: ProviderInput,
): Promise<NativeResult<ProviderView>> {
  return callNative<ProviderView>('providers_update', { id, input });
}

export function removeProvider(id: string): Promise<NativeResult<null>> {
  return callNative<null>('providers_remove', { id });
}

export function setProviderEnabled(
  id: string,
  enabled: boolean,
): Promise<NativeResult<ProviderView>> {
  return callNative<ProviderView>('providers_set_enabled', { id, enabled });
}

export function reorderProvider(
  id: string,
  newOrder: number,
): Promise<NativeResult<ProviderView[]>> {
  return callNative<ProviderView[]>('providers_reorder', { id, newOrder });
}

export function setProviderCredential(
  id: string,
  plaintext: string,
): Promise<NativeResult<null>> {
  return callNative<null>('providers_set_credential', { id, plaintext });
}

export function clearProviderCredential(id: string): Promise<NativeResult<null>> {
  return callNative<null>('providers_clear_credential', { id });
}

// ---------------------------------------------------------------------------
// Painel do Core (status/start/stop, token, cadeia) — Fatia 5c
// ---------------------------------------------------------------------------

export function getCoreStatus(): Promise<NativeResult<CoreStatusView>> {
  return callNative<CoreStatusView>('core_status');
}

export function startCore(): Promise<NativeResult<CoreStatusView>> {
  return callNative<CoreStatusView>('core_start');
}

export function stopCore(): Promise<NativeResult<CoreStatusView>> {
  return callNative<CoreStatusView>('core_stop');
}

export function getCoreTokenMasked(): Promise<NativeResult<CoreTokenView>> {
  return callNative<CoreTokenView>('core_token_masked');
}

// Copia o token no backend; o texto puro nunca chega ao frontend.
export function copyCoreToken(): Promise<NativeResult<null>> {
  return callNative<null>('core_token_copy');
}

export function rotateCoreToken(): Promise<NativeResult<CoreTokenView>> {
  return callNative<CoreTokenView>('core_token_rotate');
}

export function getCoreChain(): Promise<NativeResult<ProviderView[]>> {
  return callNative<ProviderView[]>('core_chain');
}

// Fatia 6: grava o auto-start em core.json (vale para a proxima abertura).
export function setCoreEnabled(enabled: boolean): Promise<NativeResult<CoreStatusView>> {
  return callNative<CoreStatusView>('core_set_enabled', { enabled });
}

// Fatia 6: testa a conexao do provedor (GET /models, timeout curto).
export function testProviderConnection(id: string): Promise<NativeResult<TestConnectionResult>> {
  return callNative<TestConnectionResult>('providers_test_connection', { id });
}

// ---------------------------------------------------------------------------
// Backups
// ---------------------------------------------------------------------------

export function listBackups(): Promise<NativeResult<BackupListItem[]>> {
  return callNative<BackupListItem[]>('backups_list');
}

export function createBackup(
  label: string | null,
  categories: string[],
): Promise<NativeResult<BackupResult>> {
  return callNative<BackupResult>('backup_create', { label, categories });
}

export function inspectBackup(fileName: string): Promise<NativeResult<BackupInspection>> {
  return callNative<BackupInspection>('backup_inspect', { fileName });
}

export function restoreBackup(
  fileName: string,
  categories: string[],
): Promise<NativeResult<RestoreResult>> {
  return callNative<RestoreResult>('backup_restore', { fileName, categories });
}

// ---------------------------------------------------------------------------
// Diagnostico
// ---------------------------------------------------------------------------

export function readDiagnostics(limit = 200): Promise<NativeResult<LogsView>> {
  return callNative<LogsView>('diagnostics_read', { limit });
}

export function clearDiagnostics(): Promise<NativeResult<LogsView>> {
  return callNative<LogsView>('diagnostics_clear');
}

export function runHealthCheck(): Promise<NativeResult<HealthReport>> {
  return callNative<HealthReport>('diagnostics_health');
}

export function repairIssue(issueId: string): Promise<NativeResult<RepairResult>> {
  return callNative<RepairResult>('diagnostics_repair', { issueId });
}

export function exportDiagnostics(): Promise<NativeResult<ExportResult>> {
  return callNative<ExportResult>('diagnostics_export');
}

export type ExternalLinkId = 'github' | 'youtube' | 'discord';

const EXTERNAL_LINKS: Record<ExternalLinkId, string> = {
  github: 'https://github.com/StudioSSQ',
  youtube: 'https://www.youtube.com/@DilazgamerkDEV',
  discord: 'https://discord.com/invite/dE69NBZX5V',
};

// Abre um dos links oficiais de rede social no navegador padrao. Usa o
// plugin-opener (o webview nao abre janela externa com window.open).
export async function openExternalLink(id: ExternalLinkId): Promise<NativeResult<null>> {
  try {
    const { openUrl } = await import('@tauri-apps/plugin-opener');
    await openUrl(EXTERNAL_LINKS[id]);
    return { ok: true, data: null };
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : error instanceof Error
          ? error.message
          : 'Falha ao abrir o link externo.';
    return { ok: false, error: message };
  }
}

export async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Cai para o metodo classico abaixo.
  }
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(area);
    return ok;
  } catch {
    return false;
  }
}
