import { useCallback, useEffect, useState } from 'react';
import {
  Cable,
  CircleAlert,
  CircleCheck,
  FileUp,
  List,
  LoaderCircle,
  Plus,
  RefreshCw,
  ShieldCheck,
  X,
} from 'lucide-react';
import {
  createClientManifest,
  importClientManifest,
  listOpenCodeSessions,
  loadClientInventory,
  pickClientManifestFile,
  verifyClientConnection,
} from '../lib/prototypeBridge';
import type {
  ClientCapabilities,
  ClientInventory,
  ConnectedClient,
  ConnectionVerification,
  OpenCodeSessionList,
} from '../types';
import styles from './ConnectedApps.module.css';

const CAPABILITY_LABELS: Array<{ key: keyof ClientCapabilities; label: string }> = [
  { key: 'readSessions', label: 'Ler sessões' },
  { key: 'streamEvents', label: 'Eventos em tempo real' },
  { key: 'sendMessages', label: 'Enviar mensagens' },
  { key: 'switchModel', label: 'Trocar modelo' },
  { key: 'exportHistory', label: 'Exportar histórico' },
  { key: 'restoreSessions', label: 'Restaurar sessões' },
];

function formatTime(ms: number): string {
  try {
    return new Date(ms).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit', second: '2-digit' });
  } catch {
    return '—';
  }
}

function formatDateTime(ms: number): string {
  try {
    return new Date(ms).toLocaleString('pt-BR', {
      day: '2-digit',
      month: '2-digit',
      year: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
    });
  } catch {
    return '—';
  }
}

type SessionsState =
  | { status: 'loading' }
  | { status: 'error'; error: string }
  | { status: 'success'; list: OpenCodeSessionList };

function statusLabel(status: string): string {
  switch (status) {
    case 'verificado':
      return 'verificado pelo ZENTRA';
    case 'planejado':
      return 'planejado';
    case 'disponivel-nao-implementado':
      return 'disponível, não implementado';
    case 'disponivel-nao-validado':
      return 'disponível, não validado';
    default:
      return 'não avaliado';
  }
}

function originLabel(origin: string): string {
  if (origin === 'runtime') return 'adicionado por você';
  if (origin === 'embedded') return 'embutido';
  return origin || 'desconhecida';
}

function ClientCard({
  client,
  verification,
  verifying,
  onVerify,
  sessions,
  listing,
  onListSessions,
}: {
  client: ConnectedClient;
  verification: ConnectionVerification | undefined;
  verifying: boolean;
  onVerify: (id: string) => void;
  sessions: SessionsState | undefined;
  listing: boolean;
  onListSessions: (id: string) => void;
}) {
  const { manifest } = client;
  const canProbe = manifest.adapter.probe !== 'none';
  const canListSessions = canProbe && manifest.id === 'opencode';

  return (
    <article className={styles.card}>
      <header className={styles.cardHeader}>
        <div className={styles.identity}>
          <div className={styles.iconWrap}>
            <Cable size={18} strokeWidth={1.9} aria-hidden="true" />
          </div>
          <div>
            <h3 className={styles.clientName}>{manifest.displayName}</h3>
            <p className={styles.publisher}>
              {manifest.publisher || 'Publicador não informado'} • origem{' '}
              {originLabel(client.manifestOrigin)}
              {client.version ? ` • versão ${client.version}` : ''}
            </p>
          </div>
        </div>
        <div className={styles.badges}>
          {client.detected ? (
            <span className={styles.badgeOk}>
              <CircleCheck size={12} strokeWidth={2.2} aria-hidden="true" /> Detectado
            </span>
          ) : (
            <span className={styles.badgeMuted}>
              <CircleAlert size={12} strokeWidth={2.2} aria-hidden="true" /> Não detectado
            </span>
          )}
          {verification?.verified ? (
            <span className={styles.badgeOk}>
              <ShieldCheck size={12} strokeWidth={2.2} aria-hidden="true" /> Conexão verificada
            </span>
          ) : null}
        </div>
      </header>

      <div className={styles.steps} aria-label="Estado de integração">
        {client.statusSteps.length > 0 ? (
          client.statusSteps.map((step, index) => (
            <span key={step} className={styles.step}>
              <span className={styles.stepIndex}>{index + 1}</span>
              {step}
            </span>
          ))
        ) : (
          <span className={styles.stepMuted}>Nenhuma etapa de integração concluída</span>
        )}
      </div>

      <dl className={styles.facts}>
        <div>
          <dt>Versão</dt>
          <dd>
            {client.version ?? 'Não identificada'}
            {client.versionSource ? <span className={styles.factNote}> ({client.versionSource})</span> : null}
          </dd>
        </div>
        <div>
          <dt>Processo</dt>
          <dd>
            {client.processRunning
              ? `Em execução (PID ${client.processIds.join(', ')})`
              : 'Não está em execução'}
          </dd>
        </div>
        <div className={styles.factWide}>
          <dt>Caminho de instalação</dt>
          <dd className={styles.mono}>{client.installPath ?? 'Não encontrado'}</dd>
        </div>
        <div>
          <dt>Porta local</dt>
          <dd>
            {client.listeningPorts.length > 0
              ? client.listeningPorts.map((port) => `127.0.0.1:${port}`).join(', ')
              : 'Nenhuma porta TCP em escuta'}
          </dd>
        </div>
        <div>
          <dt>Configuração</dt>
          <dd className={styles.mono}>
            {client.configPaths.length > 0 ? client.configPaths.join(' • ') : 'Não encontrada'}
          </dd>
        </div>
        <div className={styles.factWide}>
          <dt>Dados / histórico</dt>
          <dd className={styles.mono}>
            {client.dataPaths.length > 0 ? client.dataPaths.join(' • ') : 'Não encontrado'}
          </dd>
        </div>
      </dl>

      <div className={styles.capabilities}>
        {CAPABILITY_LABELS.map(({ key, label }) => (
          <span
            key={key}
            className={manifest.capabilities[key] ? styles.capOn : styles.capOff}
            title={
              manifest.capabilities[key]
                ? 'O aplicativo oferece este recurso; o ZENTRA ainda pode não tê-lo implementado.'
                : 'O aplicativo não oferece este recurso.'
            }
          >
            {label}
          </span>
        ))}
      </div>

      <div className={styles.methods}>
        <span className={styles.methodsLabel}>Mecanismos declarados</span>
        <ul>
          {manifest.connectionMethods.map((method) => (
            <li key={method.method}>
              <span className={styles.methodTransport}>{method.transport}</span>
              <span className={method.status === 'verificado' ? styles.methodVerified : styles.methodPending}>
                {statusLabel(method.status)}
              </span>
            </li>
          ))}
        </ul>
      </div>

      {manifest.limitations.length > 0 ? (
        <details className={styles.limitations}>
          <summary>Limitações conhecidas ({manifest.limitations.length})</summary>
          <ul>
            {manifest.limitations.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </details>
      ) : null}

      {verification ? (
        <p
          className={
            verification.verified
              ? styles.verificationOk
              : verification.supported
                ? styles.verificationWarn
                : styles.verificationNeutral
          }
          role="status"
        >
          {verification.verified ? (
            <CircleCheck size={15} strokeWidth={2} aria-hidden="true" />
          ) : (
            <CircleAlert size={15} strokeWidth={2} aria-hidden="true" />
          )}
          <span>
            {verification.detail}
            {verification.supported ? ` • ${verification.method} • ${formatTime(verification.checkedAtMs)}` : ''}
          </span>
        </p>
      ) : null}

      <footer className={styles.cardFooter}>
        <div className={styles.footerActions}>
          {canProbe ? (
            <button
              type="button"
              className={styles.verifyButton}
              disabled={!client.detected || verifying}
              onClick={() => onVerify(manifest.id)}
            >
              {verifying ? (
                <LoaderCircle size={15} strokeWidth={2} className={styles.spin} aria-hidden="true" />
              ) : (
                <ShieldCheck size={15} strokeWidth={2} aria-hidden="true" />
              )}
              {verifying ? 'Verificando conexão…' : 'Verificar conexão'}
            </button>
          ) : (
            <span className={styles.noProbe}>
              Verificação de conexão ainda não implementada para este cliente.
            </span>
          )}
          {canListSessions ? (
            <button
              type="button"
              className={styles.verifyButton}
              disabled={!client.detected || listing}
              onClick={() => onListSessions(manifest.id)}
            >
              {listing ? (
                <LoaderCircle size={15} strokeWidth={2} className={styles.spin} aria-hidden="true" />
              ) : (
                <List size={15} strokeWidth={2} aria-hidden="true" />
              )}
              {listing ? 'Lendo sessões…' : 'Ler sessões'}
            </button>
          ) : null}
        </div>
        {manifest.docs.length > 0 ? (
          <span className={styles.docsNote}>Documentação oficial consultada</span>
        ) : null}
      </footer>

      {canListSessions && sessions ? (
        <div
          className={styles.sessionsPanel}
          role="region"
          aria-label="Sessões do aplicativo (somente metadados)"
        >
          {sessions.status === 'loading' ? (
            <p className={styles.sessionsMuted}>
              Consultando metadados das sessões no serviço local…
            </p>
          ) : null}
          {sessions.status === 'error' ? (
            <p className={styles.sessionsError} role="alert">
              <CircleAlert size={14} strokeWidth={2} aria-hidden="true" />
              <span>{sessions.error}</span>
            </p>
          ) : null}
          {sessions.status === 'success' ? (
            sessions.list.sessions.length === 0 ? (
              <p className={styles.sessionsMuted}>
                Nenhuma sessão retornada pelo serviço local.
              </p>
            ) : (
              <>
                <div className={styles.sessionsHead}>
                  <span>{sessions.list.sessions.length} sessão(ões) • somente metadados</span>
                  <span>{formatDateTime(sessions.list.checkedAtMs)}</span>
                </div>
                <ul className={styles.sessionsList}>
                  {sessions.list.sessions.map((session) => (
                    <li key={session.id} className={styles.sessionItem}>
                      <div className={styles.sessionTop}>
                        <span className={styles.sessionTitle}>{session.title || 'Sem título'}</span>
                        <span className={styles.sessionTime}>
                          {session.updatedAtMs
                            ? `Atualizada: ${formatDateTime(session.updatedAtMs)}`
                            : 'Sem data de atualização'}
                        </span>
                      </div>
                      <div className={styles.sessionMeta}>
                        {session.createdAtMs
                          ? `Criada: ${formatDateTime(session.createdAtMs)}`
                          : 'Sem data de criação'}
                        {session.providerId || session.modelId
                          ? ` • ${session.providerId ?? 'provedor não informado'} / ${session.modelId ?? 'modelo não informado'}`
                          : ''}
                      </div>
                    </li>
                  ))}
                </ul>
                <p className={styles.sessionsNote}>
                  Somente metadados de sessão (id, título, datas e modelo); nenhum conteúdo de mensagem foi lido
                  ou exibido.
                </p>
              </>
            )
          ) : null}
        </div>
      ) : null}
    </article>
  );
}

export function ConnectedApps() {
  const [inventory, setInventory] = useState<ClientInventory | null>(null);
  const [loading, setLoading] = useState(true);
  const [verifyingId, setVerifyingId] = useState<string | null>(null);
  const [verifications, setVerifications] = useState<Record<string, ConnectionVerification>>({});
  const [sessionsByClient, setSessionsByClient] = useState<Record<string, SessionsState>>({});
  const [importing, setImporting] = useState(false);
  const [importFeedback, setImportFeedback] = useState<{
    kind: 'success' | 'error';
    message: string;
    warnings: string[];
  } | null>(null);
  const [createOpen, setCreateOpen] = useState(false);
  const [createName, setCreateName] = useState('');
  const [createConfigPath, setCreateConfigPath] = useState('');
  const [createServerUrl, setCreateServerUrl] = useState('');
  const [createError, setCreateError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);

  const refresh = useCallback(async () => {
    setLoading(true);
    const next = await loadClientInventory();
    setInventory(next);
    setLoading(false);
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const handleVerify = useCallback(async (id: string) => {
    setVerifyingId(id);
    const result = await verifyClientConnection(id);
    if (result) {
      setVerifications((previous) => ({ ...previous, [id]: result }));
    } else {
      setVerifications((previous) => ({
        ...previous,
        [id]: {
          clientId: id,
          supported: false,
          verified: false,
          detail: 'Verificação indisponível fora do aplicativo nativo.',
          method: '',
          sessionsVisible: null,
          checkedAtMs: Date.now(),
        },
      }));
    }
    setVerifyingId(null);
  }, []);

  const handleListSessions = useCallback(async (id: string) => {
    setSessionsByClient((previous) => ({ ...previous, [id]: { status: 'loading' } }));
    const result = await listOpenCodeSessions(20);
    setSessionsByClient((previous) => ({
      ...previous,
      [id]: result.ok
        ? { status: 'success', list: result.data }
        : { status: 'error', error: result.error || 'Falha ao ler sessões do serviço local.' },
    }));
  }, []);

  const handleImport = useCallback(async () => {
    setImportFeedback(null);
    const picked = await pickClientManifestFile();
    if (!picked.ok) {
      setImportFeedback({
        kind: 'error',
        message: picked.error || 'Não foi possível abrir o seletor de arquivos.',
        warnings: [],
      });
      return;
    }
    if (!picked.data) return;
    setImporting(true);
    const result = await importClientManifest(picked.data);
    setImporting(false);
    if (!result.ok) {
      setImportFeedback({
        kind: 'error',
        message: result.error || 'Não foi possível importar o aplicativo.',
        warnings: [],
      });
      return;
    }
    const data = result.data;
    setImportFeedback({
      kind: 'success',
      message: `Aplicativo "${data.displayName}" importado. A lista foi atualizada.`,
      warnings: data.warnings,
    });
    await refresh();
  }, [refresh]);

  const openCreateForm = useCallback(() => {
    setCreateName('');
    setCreateConfigPath('');
    setCreateServerUrl('');
    setCreateError(null);
    setCreateOpen(true);
  }, []);

  const closeCreateForm = useCallback(() => {
    if (creating) return;
    setCreateOpen(false);
    setCreateError(null);
  }, [creating]);

  useEffect(() => {
    if (!createOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !creating) {
        setCreateOpen(false);
        setCreateError(null);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [createOpen, creating]);

  const handleCreateSubmit = useCallback(async () => {
    const name = createName.trim();
    const configPath = createConfigPath.trim();
    const serverUrl = createServerUrl.trim();
    if (!name) {
      setCreateError('Informe o nome do aplicativo.');
      return;
    }
    if (!configPath && !serverUrl) {
      setCreateError('Informe ao menos uma pasta/arquivo de configuração ou uma URL local do servidor.');
      return;
    }
    if (configPath && !/^(\{|%|~|[A-Za-z]:)/.test(configPath)) {
      setCreateError('Informe a pasta ou o arquivo de configuração completo (ex.: %APPDATA%\\MeuApp\\config.json).');
      return;
    }
    if (
      serverUrl &&
      !configPath &&
      !/^(https?:\/\/)?(127\.0\.0\.1|localhost):\d+/i.test(serverUrl)
    ) {
      setCreateError(
        'Use um endereço local (127.0.0.1 ou localhost) com a porta, ex.: http://127.0.0.1:8765; ou informe a pasta de configuração.',
      );
      return;
    }
    setCreateError(null);
    setCreating(true);
    const result = await createClientManifest({
      name,
      configPath: configPath || null,
      serverUrl: serverUrl || null,
    });
    setCreating(false);
    if (!result.ok) {
      setCreateError(result.error || 'Não foi possível adicionar o aplicativo.');
      return;
    }
    const data = result.data;
    setCreateOpen(false);
    setImportFeedback({
      kind: 'success',
      message: `Aplicativo "${data.displayName}" adicionado. A lista foi atualizada.`,
      warnings: data.warnings,
    });
    await refresh();
  }, [createName, createConfigPath, createServerUrl, refresh]);

  return (
    <section className={styles.wrapper} aria-labelledby="clients-title">
      <header className={styles.head}>
        <div>
          <span className={styles.eyebrow}>Integrações</span>
          <h2 id="clients-title" className={styles.title}>
            Aplicativos conectados
          </h2>
          <p className={styles.subtitle}>
            Detecção dos aplicativos de IA instalados neste computador. De aplicativos conectados, somente
            metadados de sessões podem ser lidos; nenhuma mensagem é lida, exibida ou enviada.
          </p>
        </div>
        <div className={styles.headActions}>
          <button
            type="button"
            className={styles.addButton}
            onClick={openCreateForm}
            disabled={loading}
          >
            <Plus size={15} strokeWidth={2} aria-hidden="true" />
            Adicionar cliente
          </button>
          <button
            type="button"
            className={styles.importButton}
            onClick={() => void handleImport()}
            disabled={importing || loading}
          >
            {importing ? (
              <LoaderCircle size={15} strokeWidth={2} className={styles.spin} aria-hidden="true" />
            ) : (
              <FileUp size={15} strokeWidth={2} aria-hidden="true" />
            )}
            {importing ? 'Importando…' : 'Importar cliente (.json)'}
          </button>
          <button type="button" className={styles.refreshButton} onClick={() => void refresh()} disabled={loading}>
            <RefreshCw size={15} strokeWidth={2} className={loading ? styles.spin : undefined} aria-hidden="true" />
            {loading ? 'Detectando…' : 'Atualizar detecção'}
          </button>
        </div>
      </header>

      {importFeedback ? (
        <div
          className={importFeedback.kind === 'success' ? styles.importSuccess : styles.importError}
          role={importFeedback.kind === 'error' ? 'alert' : 'status'}
        >
          {importFeedback.kind === 'success' ? (
            <CircleCheck size={15} strokeWidth={2} aria-hidden="true" />
          ) : (
            <CircleAlert size={15} strokeWidth={2} aria-hidden="true" />
          )}
          <div>
            <span>{importFeedback.message}</span>
            {importFeedback.warnings.length > 0 ? (
              <ul className={styles.importWarnings}>
                {importFeedback.warnings.map((warning) => (
                  <li key={warning}>{warning}</li>
                ))}
              </ul>
            ) : null}
          </div>
        </div>
      ) : null}

      {!inventory && !loading ? (
        <p className={styles.empty}>
          Prévia web: a detecção real de aplicativos só funciona no aplicativo instalado.
        </p>
      ) : null}

      {inventory ? (
        <>
          <div className={styles.metaRow}>
            <span>
              Última verificação: {formatTime(inventory.scannedAtMs)} • {inventory.clients.length} aplicativo(s)
              na lista
            </span>
            <details className={styles.methodsDetails}>
              <summary>Fontes da detecção</summary>
              <ul>
                {inventory.scanMethods.map((method) => (
                  <li key={method}>{method}</li>
                ))}
              </ul>
              <ul className={styles.originList}>
                {inventory.clients.map((client) => (
                  <li key={client.manifest.id}>
                    {client.manifest.displayName}: origem {originLabel(client.manifestOrigin)}
                    {client.manifestSourcePath ? ` (${client.manifestSourcePath})` : ''}
                  </li>
                ))}
              </ul>
            </details>
          </div>

          {inventory.warnings.length > 0 ? (
            <p className={styles.warning} role="alert">
              {inventory.warnings.join(' • ')}
            </p>
          ) : null}

          <div className={styles.grid}>
            {inventory.clients.map((client) => (
              <ClientCard
                key={client.manifest.id}
                client={client}
                verification={verifications[client.manifest.id]}
                verifying={verifyingId === client.manifest.id}
                onVerify={(id) => void handleVerify(id)}
                sessions={sessionsByClient[client.manifest.id]}
                listing={sessionsByClient[client.manifest.id]?.status === 'loading'}
                onListSessions={(id) => void handleListSessions(id)}
              />
            ))}
          </div>

          <p className={styles.footnote}>
            <ShieldCheck size={14} strokeWidth={1.9} aria-hidden="true" />
            A senha local do serviço permanece somente em memória e nunca é exibida nem gravada. Use
            "Adicionar cliente" ou "Importar cliente (.json)" para incluir novos aplicativos; a lista é
            atualizada na hora.
          </p>
        </>
      ) : null}

      {createOpen ? (
        <div className={styles.modalOverlay} role="presentation" onClick={closeCreateForm}>
          <div
            className={styles.modal}
            role="dialog"
            aria-modal="true"
            aria-labelledby="create-client-title"
            onClick={(event) => event.stopPropagation()}
          >
            <header className={styles.modalHead}>
              <div>
                <h3 id="create-client-title" className={styles.modalTitle}>
                  Adicionar cliente
                </h3>
                <p className={styles.modalSubtitle}>
                  Informe os dados do aplicativo para incluí-lo na lista.
                </p>
              </div>
              <button
                type="button"
                className={styles.modalClose}
                onClick={closeCreateForm}
                aria-label="Fechar formulário"
                disabled={creating}
              >
                <X size={16} strokeWidth={2} aria-hidden="true" />
              </button>
            </header>
            <form
              className={styles.form}
              onSubmit={(event) => {
                event.preventDefault();
                void handleCreateSubmit();
              }}
            >
              <label className={styles.formField}>
                <span className={styles.formLabel}>Nome do aplicativo *</span>
                <input
                  className={styles.formInput}
                  type="text"
                  value={createName}
                  onChange={(event) => setCreateName(event.target.value)}
                  placeholder="Ex.: Meu Aplicativo"
                  disabled={creating}
                  autoFocus
                />
                <span className={styles.formHint}>
                  Como o aplicativo aparece na lista.
                </span>
              </label>
              <label className={styles.formField}>
                <span className={styles.formLabel}>Pasta ou arquivo de configuração (opcional)</span>
                <input
                  className={styles.formInput}
                  type="text"
                  value={createConfigPath}
                  onChange={(event) => setCreateConfigPath(event.target.value)}
                  placeholder="%APPDATA%\MeuApp\config.json"
                  disabled={creating}
                />
                <span className={styles.formHint}>
                  Campo opcional. Aceita atalhos como %APPDATA% ou {'{USERPROFILE}'}; pastas são verificadas
                  automaticamente.
                </span>
              </label>
              <label className={styles.formField}>
                <span className={styles.formLabel}>URL local do servidor (opcional)</span>
                <input
                  className={styles.formInput}
                  type="text"
                  value={createServerUrl}
                  onChange={(event) => setCreateServerUrl(event.target.value)}
                  placeholder="http://127.0.0.1:PORT"
                  disabled={creating}
                />
                <span className={styles.formHint}>
                  Campo opcional. Use apenas endereços locais (127.0.0.1 ou localhost) com a porta, ex.:
                  http://127.0.0.1:8765.
                </span>
              </label>
              {createError ? (
                <p className={styles.formError} role="alert">
                  <CircleAlert size={15} strokeWidth={2} aria-hidden="true" />
                  <span>{createError}</span>
                </p>
              ) : null}
              <div className={styles.formActions}>
                <button
                  type="button"
                  className={styles.secondaryButton}
                  onClick={closeCreateForm}
                  disabled={creating}
                >
                  Cancelar
                </button>
                <button type="submit" className={styles.primaryButton} disabled={creating}>
                  {creating ? (
                    <LoaderCircle size={15} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                  ) : (
                    <Plus size={15} strokeWidth={2} aria-hidden="true" />
                  )}
                  {creating ? 'Criando…' : 'Criar cliente'}
                </button>
              </div>
            </form>
          </div>
        </div>
      ) : null}
    </section>
  );
}
