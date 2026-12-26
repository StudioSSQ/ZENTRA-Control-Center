import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  CircleAlert,
  CircleCheck,
  Download,
  FileText,
  FolderOpen,
  ListFilter,
  LoaderCircle,
  Play,
  RefreshCw,
  ShieldCheck,
  Stethoscope,
  Trash2,
  Wrench,
} from 'lucide-react';
import {
  clearDiagnostics,
  exportDiagnostics,
  getCoreStatus,
  listProviders,
  loadClientInventory,
  openDataFolder,
  readDiagnostics,
  repairIssue,
  runHealthCheck,
} from '../../lib/prototypeBridge';
import type {
  ClientInventory,
  HealthReport,
  LogEntry,
  LogsView,
} from '../../types';
import { useSettings } from './SettingsContext';
import {
  Button,
  Card,
  formatBytes,
  formatIso,
  HelpTip,
  Notice,
  PanelHead,
  SettingRow,
  StatusPill,
  Toggle,
  type PillTone,
} from './SettingsUi';
import styles from './Settings.module.css';

type Message = { tone: 'ok' | 'error' | 'info'; text: string } | null;

const LEVEL_OPTIONS = [
  { value: 'error', pt: 'Somente erros', en: 'Errors only' },
  { value: 'warn', pt: 'Avisos e erros', en: 'Warnings and errors' },
  { value: 'info', pt: 'Informativo (padrão ao ativar)', en: 'Informational (default when enabled)' },
  { value: 'debug', pt: 'Depuração (detalhado)', en: 'Debug (detailed)' },
];

function levelTone(level: string): PillTone {
  switch (level) {
    case 'error':
      return 'error';
    case 'warn':
      return 'warn';
    case 'debug':
      return 'muted';
    default:
      return 'info';
  }
}

function checkTone(status: string): PillTone {
  switch (status) {
    case 'ok':
      return 'ok';
    case 'warn':
      return 'warn';
    case 'error':
      return 'error';
    default:
      return 'info';
  }
}

function checkLabel(status: string, lang: 'pt-BR' | 'en'): string {
  switch (status) {
    case 'ok':
      return lang === 'en' ? 'OK' : 'OK';
    case 'warn':
      return lang === 'en' ? 'Attention' : 'Atenção';
    case 'error':
      return lang === 'en' ? 'Failure' : 'Falha';
    default:
      return lang === 'en' ? 'Info' : 'Informativo';
  }
}

export function DiagnosticsPanel() {
  const { bundle, tr, lang, updateGeneral, saving, reload, nativeAvailable } = useSettings();
  const { general } = bundle;
  const [logs, setLogs] = useState<LogsView | null>(null);
  const [logsBusy, setLogsBusy] = useState(false);
  const [levelFilter, setLevelFilter] = useState('all');
  const [textFilter, setTextFilter] = useState('');
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [showAllEvents, setShowAllEvents] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [checking, setChecking] = useState(false);
  const [repairingId, setRepairingId] = useState<string | null>(null);
  const [inventory, setInventory] = useState<ClientInventory | null>(null);
  const [inventoryLoaded, setInventoryLoaded] = useState(false);
  const [coreStatus, setCoreStatus] = useState<{ state: string; addr: string | null; port: number } | null>(null);
  const [coreLoaded, setCoreLoaded] = useState(false);
  const [providers, setProviders] = useState<{ id: string; name: string; enabled: boolean; order: number }[] | null>(null);
  const [providersLoaded, setProvidersLoaded] = useState(false);
  const [message, setMessage] = useState<Message>(null);

  const loadLogs = useCallback(async () => {
    setLogsBusy(true);
    const result = await readDiagnostics(200);
    setLogsBusy(false);
    if (result.ok) setLogs(result.data);
  }, []);

  const loadCoreStatus = useCallback(async () => {
    const result = await getCoreStatus();
    if (result.ok) {
      setCoreStatus({ state: result.data.state, addr: result.data.addr, port: result.data.port });
    } else {
      setCoreStatus(null);
    }
    setCoreLoaded(true);
  }, []);

  const loadProviders = useCallback(async () => {
    const result = await listProviders();
    if (result.ok) {
      setProviders(result.data.map((p) => ({ id: p.id, name: p.name, enabled: p.enabled, order: p.order })));
    } else {
      setProviders(null);
    }
    setProvidersLoaded(true);
  }, []);

  useEffect(() => {
    void loadLogs();
    void loadCoreStatus();
    void loadProviders();
    void loadClientInventory().then((inv) => {
      setInventory(inv);
      setInventoryLoaded(true);
    });
  }, [loadLogs, loadCoreStatus, loadProviders]);

  const filteredEntries = useMemo(() => {
    if (!logs) return [] as LogEntry[];
    const text = textFilter.trim().toLowerCase();
    return logs.entries.filter((entry) => {
      if (levelFilter !== 'all' && entry.level !== levelFilter) return false;
      if (!text) return true;
      return [entry.component, entry.category, entry.operation, entry.result, entry.detail, entry.traceId, entry.errorCode ?? '']
        .join(' ')
        .toLowerCase()
        .includes(text);
    });
  }, [logs, levelFilter, textFilter]);

  const visibleEntries = showAllEvents ? filteredEntries : filteredEntries.slice(0, 10);

  const handleHealth = async () => {
    setMessage(null);
    setChecking(true);
    const result = await runHealthCheck();
    setChecking(false);
    if (!result.ok) {
      setMessage({ tone: 'error', text: result.error });
      return;
    }
    setHealth(result.data);
    await loadLogs();
  };

  const handleRepair = async (checkId: string, repairId: string) => {
    setMessage(null);
    setRepairingId(checkId);
    const result = await repairIssue(repairId);
    setRepairingId(null);
    if (!result.ok) {
      setMessage({ tone: 'error', text: result.error });
      return;
    }
    setMessage({ tone: 'ok', text: result.data.message });
    await reload();
    const report = await runHealthCheck();
    if (report.ok) setHealth(report.data);
    await loadLogs();
  };

  const handleClear = async () => {
    setMessage(null);
    const result = await clearDiagnostics();
    setConfirmClear(false);
    if (!result.ok) {
      setMessage({ tone: 'error', text: result.error });
      return;
    }
    setLogs(result.data);
    setMessage({
      tone: 'ok',
      text: tr('Eventos de diagnóstico da sessão foram limpos.', 'Diagnostic events for this session were cleared.'),
    });
  };

  const handleExport = async () => {
    setMessage(null);
    setExporting(true);
    const result = await exportDiagnostics();
    setExporting(false);
    if (!result.ok) {
      setMessage({ tone: 'error', text: result.error });
      return;
    }
    setMessage({
      tone: 'ok',
      text: tr(
        `Relatório exportado localmente: ${result.data.path}. Nada foi transmitido; o envio é decisão do usuário.`,
        `Report exported locally: ${result.data.path}. Nothing was sent; sending is the user's decision.`,
      ),
    });
    await loadLogs();
  };

  const toggleExpanded = (key: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const detectedClients = inventory?.clients.filter((c) => c.detected) ?? [];
  const opencode = inventory?.clients.find((c) => c.manifest.id === 'opencode');
  const messageTone = message?.tone === 'ok' ? 'ok' : message?.tone === 'error' ? 'error' : 'info';

  return (
    <>
      <PanelHead
        title={tr('Diagnóstico', 'Diagnostics')}
        description={tr(
          'Estado do sistema, registros estruturados, verificação de saúde com reparos identificados e controle do Core. Fatos e hipóteses são apresentados separadamente.',
          'System state, structured logs, health checks with identified repairs and Core control. Facts and hypotheses are shown separately.',
        )}
      />

      {message ? (
        <Notice
          tone={messageTone}
          icon={
            message.tone === 'ok' ? (
              <CircleCheck size={16} strokeWidth={2} aria-hidden="true" />
            ) : message.tone === 'error' ? (
              <CircleAlert size={16} strokeWidth={2} aria-hidden="true" />
            ) : (
              <Stethoscope size={16} strokeWidth={2} aria-hidden="true" />
            )
          }
        >
          {message.text}
        </Notice>
      ) : null}

      <Card
        title={tr('Estado do sistema', 'System state')}
        description={tr(
          'Resumo do que está ativo agora. “Não integrado” não é falha: é um recurso ainda ausente desta versão.',
          'Summary of what is active now. “Not integrated” is not a failure: it is a feature not present in this version yet.',
        )}
      >
        <div className={styles.stateGrid}>
          <div className={styles.stateCard}>
            <span className={styles.stateLabel}>Core</span>
            {!coreLoaded ? (
              <StatusPill tone="muted">{tr('Consultando…', 'Checking…')}</StatusPill>
            ) : coreStatus?.state === 'running' ? (
              <StatusPill tone="ok">{tr('Em execução', 'Running')}</StatusPill>
            ) : coreStatus?.state === 'error' ? (
              <StatusPill tone="error">{tr('Erro', 'Error')}</StatusPill>
            ) : (
              <StatusPill tone="warn">{tr('Parado', 'Stopped')}</StatusPill>
            )}
            <p>
              {!coreLoaded
                ? tr('Lendo o estado real do Core.', 'Reading the real Core state.')
                : coreStatus?.state === 'running'
                  ? tr('Roteador local do ZENTRA.', 'ZENTRA local router.')
                  : coreStatus?.state === 'error'
                    ? tr('Falha ao ler o estado do Core.', 'Could not read Core state.')
                    : tr('O Core não está em execução. Inicie-o em Roteamento.', 'The Core is not running. Start it in Routing.')}
            </p>
          </div>
          <div className={styles.stateCard}>
            <span className={styles.stateLabel}>{tr('Provedores', 'Providers')}</span>
            {!providersLoaded ? (
              <StatusPill tone="muted">{tr('Consultando…', 'Checking…')}</StatusPill>
            ) : providers?.length === 0 ? (
              <StatusPill tone="warn">{tr('Nenhum cadastrado', 'None registered')}</StatusPill>
            ) : (
              <StatusPill tone="ok">{providers?.length ?? 0} {tr('cadastrado(s)', 'registered')}</StatusPill>
            )}
            <p>
              {!providersLoaded
                ? tr('Lendo a lista real de provedores.', 'Reading the real providers list.')
                : tr('Configurados em Provedores.', 'Configured in Providers.')}
            </p>
          </div>
          <div className={styles.stateCard}>
            <span className={styles.stateLabel}>{tr('Aplicativos', 'Applications')}</span>
            <StatusPill tone={detectedClients.length > 0 ? 'ok' : 'muted'}>
              {!inventoryLoaded
                ? tr('Consultando…', 'Checking…')
                : `${detectedClients.length} ${tr('detectado(s)', 'detected')}`}
            </StatusPill>
            <p>
              {!inventoryLoaded
                ? tr('Executando detecção local…', 'Running local detection…')
                : detectedClients.length > 0
                  ? detectedClients.map((c) => c.manifest.displayName).join(', ')
                  : tr('Nenhum aplicativo compatível detectado.', 'No compatible app detected.')}
            </p>
          </div>
          <div className={styles.stateCard}>
            <span className={styles.stateLabel}>{tr('Conexões', 'Connections')}</span>
            <StatusPill tone={opencode?.processRunning ? 'ok' : 'muted'}>
              {opencode?.processRunning ? tr('Serviço local ativo', 'Local service active') : tr('Verificação sob demanda', 'On-demand check')}
            </StatusPill>
            <p>
              {tr(
                'A autenticação local dos aplicativos é testada de verdade em “Verificar saúde”.',
                'Local authentication of applications is really tested in “Check health”.',
              )}
            </p>
          </div>
          <div className={styles.stateCard}>
            <span className={styles.stateLabel}>{tr('Última verificação', 'Last check')}</span>
            <StatusPill tone={health ? (health.summary.error > 0 ? 'error' : health.summary.warn > 0 ? 'warn' : 'ok') : 'muted'}>
              {health ? formatIso(health.checkedAt, lang) : tr('Ainda não executada', 'Not run yet')}
            </StatusPill>
            <p>
              {health
                ? tr(
                    `${health.summary.total} verificações em ${health.durationMs} ms: ${health.summary.ok} OK, ${health.summary.warn} atenção, ${health.summary.error} falha(s), ${health.summary.info} informativo(s).`,
                    `${health.summary.total} checks in ${health.durationMs} ms: ${health.summary.ok} OK, ${health.summary.warn} attention, ${health.summary.error} failure(s), ${health.summary.info} informational.`,
                  )
                : tr('Clique em “Verificar saúde” para medir o estado real.', 'Click “Check health” to measure the real state.')}
            </p>
          </div>
        </div>
      </Card>

      <Card
        title={tr('Logs e eventos', 'Logs and events')}
        description={tr(
          'Registro estruturado com data e hora, componente, categoria, operação, Trace ID, resultado, duração, códigos, causa, tentativas, fallback e ação corretiva.',
          'Structured log with timestamp, component, category, operation, Trace ID, result, duration, codes, cause, attempts, fallback and corrective action.',
        )}
        aside={
          <StatusPill tone={general.diagnosticsEnabled ? 'ok' : 'muted'}>
            {general.diagnosticsEnabled ? tr('Registro ativado', 'Logging enabled') : tr('Desativado por padrão', 'Off by default')}
          </StatusPill>
        }
      >
        <SettingRow
          title={tr('Registrar eventos de diagnóstico em disco', 'Record diagnostic events to disk')}
          description={tr(
            'Desativado por padrão. Quando ativado, grava apenas eventos técnicos em logs/diagnostics.log. Nunca grava credenciais, tokens, cabeçalhos de autorização ou conteúdo privado de conversas.',
            'Off by default. When enabled, writes only technical events to logs/diagnostics.log. Never writes credentials, tokens, authorization headers or private conversation content.',
          )}
          help={tr(
            'O nível controla o mínimo registrado: “Somente erros” grava menos; “Depuração” grava mais detalhes.',
            'The level sets the minimum recorded: “Errors only” records less; “Debug” records more details.',
          )}
        >
          <Toggle
            checked={general.diagnosticsEnabled}
            onChange={(next) => void updateGeneral({ diagnosticsEnabled: next })}
            disabled={saving}
            label={tr('Registrar eventos de diagnóstico em disco', 'Record diagnostic events to disk')}
          />
        </SettingRow>

        <SettingRow
          title={tr('Nível de registro', 'Log level')}
          description={tr(
            'Aplica-se aos próximos eventos gravados. O nível padrão ao ativar é “Informativo”.',
            'Applies to the next recorded events. The default level when enabled is “Informational”.',
          )}
        >
          <select
            className={styles.select}
            aria-label={tr('Nível de registro', 'Log level')}
            value={general.diagnosticsLevel}
            disabled={saving || !general.diagnosticsEnabled}
            onChange={(event) => void updateGeneral({ diagnosticsLevel: event.target.value })}
          >
            {LEVEL_OPTIONS.map((option) => (
              <option key={option.value} value={option.value}>
                {lang === 'en' ? option.en : option.pt}
              </option>
            ))}
          </select>
        </SettingRow>

        <div className={styles.toolbarRow}>
          <Button
            icon={logsBusy ? <LoaderCircle size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" /> : <RefreshCw size={14} strokeWidth={2} aria-hidden="true" />}
            disabled={logsBusy}
            onClick={() => void loadLogs()}
          >
            {logsBusy ? tr('Consultando…', 'Reading…') : tr('Consultar registros', 'Read logs')}
          </Button>
          <Button
            icon={<FolderOpen size={14} strokeWidth={2} aria-hidden="true" />}
            disabled={!nativeAvailable}
            onClick={() =>
              void openDataFolder('logs').then((res) => {
                if (!res.ok) setMessage({ tone: 'error', text: res.error });
              })
            }
          >
            {tr('Abrir pasta de logs', 'Open logs folder')}
          </Button>
          <Button
            icon={
              exporting ? (
                <LoaderCircle size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
              ) : (
                <Download size={14} strokeWidth={2} aria-hidden="true" />
              )
            }
            disabled={exporting || !nativeAvailable}
            onClick={() => void handleExport()}
          >
            {exporting ? tr('Exportando…', 'Exporting…') : tr('Exportar relatório', 'Export report')}
          </Button>
          {!confirmClear ? (
            <Button
              icon={<Trash2 size={14} strokeWidth={2} aria-hidden="true" />}
              disabled={!nativeAvailable}
              onClick={() => setConfirmClear(true)}
            >
              {tr('Limpar eventos da sessão', 'Clear session events')}
            </Button>
          ) : (
            <span className={styles.inlineConfirm}>
              <span>{tr('Limpar o arquivo de eventos?', 'Clear the events file?')}</span>
              <Button variant="ghost" onClick={() => setConfirmClear(false)}>
                {tr('Cancelar', 'Cancel')}
              </Button>
              <Button variant="danger" onClick={() => void handleClear()}>
                {tr('Limpar', 'Clear')}
              </Button>
            </span>
          )}
        </div>

        {logs ? (
          <>
            <div className={styles.filterRow}>
              <label className={styles.filterField}>
                <ListFilter size={14} strokeWidth={2} aria-hidden="true" />
                <span>{tr('Filtrar por nível', 'Filter by level')}</span>
                <select
                  className={styles.select}
                  value={levelFilter}
                  onChange={(event) => setLevelFilter(event.target.value)}
                >
                  <option value="all">{tr('Todos', 'All')}</option>
                  <option value="error">{tr('Erro', 'Error')}</option>
                  <option value="warn">{tr('Aviso', 'Warning')}</option>
                  <option value="info">{tr('Informativo', 'Info')}</option>
                  <option value="debug">{tr('Depuração', 'Debug')}</option>
                </select>
              </label>
              <label className={styles.filterField}>
                <span>{tr('Buscar', 'Search')}</span>
                <input
                  type="text"
                  className={styles.textInput}
                  value={textFilter}
                  placeholder={tr('Componente, operação, Trace ID…', 'Component, operation, Trace ID…')}
                  onChange={(event) => setTextFilter(event.target.value)}
                />
              </label>
              <span className={styles.filterCount}>
                {filteredEntries.length} {tr('de', 'of')} {logs.totalEntries} {tr('evento(s)', 'event(s)')} •{' '}
                {formatBytes(logs.fileBytes)}
                {logs.malformedLines > 0 ? ` • ${logs.malformedLines} ${tr('linha(s) inválida(s) ignorada(s)', 'invalid line(s) ignored')}` : ''}
              </span>
            </div>

            {filteredEntries.length === 0 ? (
              <p className={styles.emptyText}>
                {logs.totalEntries === 0
                  ? general.diagnosticsEnabled
                    ? tr(
                        'Nenhum evento gravado ainda. Salve uma configuração, crie um backup ou execute uma verificação de saúde para gerar registros.',
                        'No events recorded yet. Save a setting, create a backup or run a health check to generate records.',
                      )
                    : tr(
                        'O registro de diagnóstico está desativado por padrão. Ative-o acima para começar a gravar eventos reais.',
                        'Diagnostic logging is off by default. Enable it above to start recording real events.',
                      )
                  : tr('Nenhum evento corresponde aos filtros.', 'No event matches the filters.')}
              </p>
            ) : (
              <ul className={styles.logList}>
                {visibleEntries.map((entry, index) => {
                  const key = `${entry.timestampMs}-${index}`;
                  const open = expanded.has(key);
                  return (
                    <li key={key} className={styles.logEntry}>
                      <div className={styles.logHead}>
                        <div className={styles.logTitle}>
                          <StatusPill tone={levelTone(entry.level)}>{entry.level.toUpperCase()}</StatusPill>
                          <strong>{entry.component}</strong>
                          <span className={styles.logOperation}>{entry.operation}</span>
                          <span className={styles.logResult}>{entry.result}</span>
                        </div>
                        <span className={styles.logTime}>{formatIso(entry.timestamp, lang)}</span>
                      </div>
                      <p className={styles.logDetail}>{entry.detail}</p>
                      <div className={styles.logFoot}>
                        <span>
                          {tr('Categoria', 'Category')}: {entry.category} • Trace ID: <code>{entry.traceId}</code>
                        </span>
                        <button type="button" className={styles.linkButton} onClick={() => toggleExpanded(key)}>
                          {open ? tr('Ocultar detalhes', 'Hide details') : tr('Ver detalhes estruturados', 'Show structured details')}
                        </button>
                      </div>
                      {open ? (
                        <dl className={styles.logDetails}>
                          <div><dt>{tr('Data e hora', 'Timestamp')}</dt><dd>{entry.timestamp}</dd></div>
                          <div><dt>{tr('Componente', 'Component')}</dt><dd>{entry.component}</dd></div>
                          <div><dt>{tr('Categoria', 'Category')}</dt><dd>{entry.category}</dd></div>
                          <div><dt>{tr('Operação', 'Operation')}</dt><dd>{entry.operation}</dd></div>
                          <div><dt>Trace ID</dt><dd>{entry.traceId}</dd></div>
                          <div><dt>Request ID</dt><dd>{entry.requestId ?? '—'}</dd></div>
                          <div><dt>{tr('Resultado', 'Result')}</dt><dd>{entry.result}</dd></div>
                          <div><dt>{tr('Duração', 'Duration')}</dt><dd>{entry.durationMs !== null ? `${entry.durationMs} ms` : '—'}</dd></div>
                          <div><dt>{tr('Código HTTP', 'HTTP status')}</dt><dd>{entry.httpStatus ?? '—'}</dd></div>
                          <div><dt>{tr('Código de erro', 'Error code')}</dt><dd>{entry.errorCode ?? '—'}</dd></div>
                          <div><dt>{tr('Causa', 'Cause')}</dt><dd>{entry.cause ?? '—'} {entry.causeKind ? `(${entry.causeKind})` : ''}</dd></div>
                          <div><dt>{tr('Tentativas', 'Attempts')}</dt><dd>{entry.attempts ?? '—'}</dd></div>
                          <div><dt>Fallback</dt><dd>{entry.fallback ?? '—'}</dd></div>
                          <div><dt>{tr('Ação corretiva', 'Corrective action')}</dt><dd>{entry.correctiveAction ?? '—'}</dd></div>
                        </dl>
                      ) : null}
                    </li>
                  );
                })}
              </ul>
            )}

            {filteredEntries.length > 10 ? (
              <div className={styles.toolbarRow}>
                <Button
                  variant="secondary"
                  onClick={() => setShowAllEvents((prev) => !prev)}
                >
                  {showAllEvents
                    ? tr('Mostrar menos', 'Show less')
                    : tr(`Ver todos os eventos (${filteredEntries.length})`, `Show all events (${filteredEntries.length})`)}
                </Button>
              </div>
            ) : null}

            <p className={styles.inlineNote}>
              <FileText size={13} strokeWidth={1.9} aria-hidden="true" />{' '}
              {tr('Arquivo:', 'File:')} <code>{logs.filePath}</code>.{' '}
              {tr('O relatório exportado fica em', 'The exported report is saved in')} <code>{bundle.storage.exportsDir || '—'}</code>.{' '}
              {tr('Nenhum envio automático é feito.', 'Nothing is sent automatically.')}
            </p>
          </>
        ) : (
          <p className={styles.emptyText}>{tr('Carregando registros…', 'Loading logs…')}</p>
        )}
      </Card>

      <Card
        title={tr('Diagnóstico e reparação', 'Diagnostics and repair')}
        description={tr(
          'Verifica pasta de dados, preferências, perfil visual, aplicativos adicionados, pasta de logs, conflitos de porta, processos ZENTRA, aplicativos conectados e autenticação local dos aplicativos. Fatos são medições; hipóteses são possibilidades não confirmadas.',
          'Checks data folder, preferences, visual profile, added applications, logs folder, port conflicts, ZENTRA processes, connected apps and local authentication of applications. Facts are measurements; hypotheses are unconfirmed possibilities.',
        )}
        aside={
          <Button
            variant="primary"
            icon={
              checking ? (
                <LoaderCircle size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
              ) : (
                <Play size={14} strokeWidth={2} aria-hidden="true" />
              )
            }
            disabled={checking || !nativeAvailable}
            onClick={() => void handleHealth()}
          >
            {checking ? tr('Verificando…', 'Checking…') : tr('Verificar saúde', 'Check health')}
          </Button>
        }
      >
        {!health ? (
          <p className={styles.emptyText}>
            {tr(
              'Nenhuma verificação executada nesta tela. A verificação lê processos e portas locais e pode levar alguns segundos.',
              'No check run on this screen. The check reads local processes and ports and may take a few seconds.',
            )}
          </p>
        ) : (
          <>
            <div className={styles.summaryRow}>
              <StatusPill tone="ok">{health.summary.ok} OK</StatusPill>
              <StatusPill tone="warn">{health.summary.warn} {tr('atenção', 'attention')}</StatusPill>
              <StatusPill tone="error">{health.summary.error} {tr('falha(s)', 'failure(s)')}</StatusPill>
              <StatusPill tone="info">{health.summary.info} {tr('informativo(s)', 'informational')}</StatusPill>
              <span className={styles.inlineNote}>
                {tr('Executada em', 'Run at')} {formatIso(health.checkedAt, lang)} • {health.durationMs} ms
              </span>
            </div>
            <ul className={styles.healthList}>
              {health.checks.map((check) => (
                <li key={check.id} className={styles.healthItem}>
                  <div className={styles.healthHead}>
                    <StatusPill tone={checkTone(check.status)}>{checkLabel(check.status, lang)}</StatusPill>
                    <strong>{check.label}</strong>
                    <span className={styles.healthTime}>{check.durationMs} ms</span>
                  </div>
                  <p className={styles.healthFact}>
                    <span className={styles.tagFact}>{tr('Fato', 'Fact')}</span> {check.fact}
                  </p>
                  {check.hypothesis ? (
                    <p className={styles.healthHypothesis}>
                      <span className={styles.tagHypothesis}>{tr('Hipótese', 'Hypothesis')}</span> {check.hypothesis}
                    </p>
                  ) : null}
                  {check.repairId && check.repairLabel ? (
                    <div className={styles.healthRepair}>
                      <Button
                        icon={
                          repairingId === check.id ? (
                            <LoaderCircle size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                          ) : (
                            <Wrench size={14} strokeWidth={2} aria-hidden="true" />
                          )
                        }
                        disabled={repairingId !== null}
                        onClick={() => void handleRepair(check.id, check.repairId as string)}
                      >
                        {repairingId === check.id ? tr('Reparando…', 'Repairing…') : check.repairLabel}
                      </Button>
                    </div>
                  ) : null}
                </li>
              ))}
            </ul>
            <p className={styles.inlineNote}>
              <HelpTip
                text={tr(
                  'Só existem botões de reparo para causas com solução segura identificada. Processos desconhecidos e portas ocupadas são apenas informados.',
                  'Repair buttons exist only for causes with a known safe fix. Unknown processes and busy ports are only reported.',
                )}
              />{' '}
              {tr(
                'Reparos disponíveis preservam arquivos inválidos antes de restaurar padrões.',
                'Available repairs preserve invalid files before restoring defaults.',
              )}
            </p>
          </>
        )}
      </Card>

      <Card
        title={tr('Controle do Core', 'Core control')}
        description={tr(
          'O estado do Core (em execução, parado ou erro) é exibido acima. Iniciar, parar e reiniciar o Core são feitos na área Roteamento.',
          'The Core state (running, stopped or error) is shown above. Start, stop and restart of the Core are done in the Routing area.',
        )}
      >
        <Notice tone="info" icon={<Stethoscope size={16} strokeWidth={2} aria-hidden="true" />}>
          {tr(
            'Use a área Roteamento para iniciar ou parar o Core. O estado é lido em tempo real do processo local.',
            'Use the Routing area to start or stop the Core. The state is read in real time from the local process.',
          )}
        </Notice>
      </Card>

      <p className={styles.footnote}>
        <ShieldCheck size={14} strokeWidth={1.9} aria-hidden="true" />
        <span>
          {tr(
            'Fatos e hipóteses são sempre separados. A exportação é manual e local; o ZENTRA não transmite relatórios. Datas são registradas em UTC e exibidas no fuso local.',
            'Facts and hypotheses are always separate. Export is manual and local; ZENTRA does not transmit reports. Dates are recorded in UTC and shown in local time.',
          )}
        </span>
      </p>
    </>
  );
}
