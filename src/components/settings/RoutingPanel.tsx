import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  Check,
  CircleAlert,
  Copy,
  KeyRound,
  Loader2,
  Play,
  RefreshCw,
  RotateCcw,
  Square,
} from 'lucide-react';
import { Modal } from '../Modal';
import {
  copyCoreToken,
  copyText,
  getCoreChain,
  getCoreStatus,
  getCoreTokenMasked,
  reorderProvider,
  rotateCoreToken,
  setCoreEnabled,
  startCore,
  stopCore,
} from '../../lib/prototypeBridge';
import type { CoreStatusView, ProviderView } from '../../types';
import { useSettings } from './SettingsContext';
import { Button, Card, Notice, PanelHead } from './SettingsUi';
import styles from './RoutingPanel.module.css';

export function RoutingPanel() {
  const { tr, goToSection } = useSettings();
  const [status, setStatus] = useState<CoreStatusView | null>(null);
  const [chain, setChain] = useState<ProviderView[]>([]);
  const [masked, setMasked] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [copied, setCopied] = useState<'token' | 'snippet' | null>(null);
  const [rotateOpen, setRotateOpen] = useState(false);
  const [rotating, setRotating] = useState(false);
  const [autoStart, setAutoStart] = useState(false);
  const [savingAuto, setSavingAuto] = useState(false);
  const copiedTimer = useRef<number | null>(null);

  const load = useCallback(async (showSpinner = false) => {
    if (showSpinner) setLoading(true);
    const [statusRes, chainRes, tokenRes] = await Promise.all([
      getCoreStatus(),
      getCoreChain(),
      getCoreTokenMasked(),
    ]);
    if (!statusRes.ok || !chainRes.ok || !tokenRes.ok) {
      const message = !statusRes.ok
        ? statusRes.error
        : !chainRes.ok
          ? chainRes.error
          : !tokenRes.ok
            ? tokenRes.error
            : 'Falha ao carregar o Core.';
      setLoadError(message);
    } else {
      setStatus(statusRes.data);
      setAutoStart(statusRes.data.enabled);
      setChain(chainRes.data);
      setMasked(tokenRes.data.masked);
      setLoadError(null);
      setActionError(null);
    }
    setLoading(false);
  }, []);

  useEffect(() => {
    void load(true);
  }, [load]);

  useEffect(
    () => () => {
      if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
    },
    [],
  );

  const flashCopied = (kind: 'token' | 'snippet') => {
    setCopied(kind);
    if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
    copiedTimer.current = window.setTimeout(() => setCopied(null), 2000);
  };

  const handleStart = async () => {
    setBusy(true);
    setActionError(null);
    const result = await startCore();
    if (result.ok) {
      setStatus(result.data);
    } else {
      setActionError(result.error);
      const refresh = await getCoreStatus();
      if (refresh.ok) setStatus(refresh.data);
    }
    setBusy(false);
  };

  const handleStop = async () => {
    setBusy(true);
    setActionError(null);
    const result = await stopCore();
    if (result.ok) {
      setStatus(result.data);
    } else {
      setActionError(result.error);
      const refresh = await getCoreStatus();
      if (refresh.ok) setStatus(refresh.data);
    }
    setBusy(false);
  };

  // O texto puro do token nunca passa pelo estado do React: o backend copia.
  const handleCopyToken = async () => {
    setActionError(null);
    const result = await copyCoreToken();
    if (result.ok) flashCopied('token');
    else setActionError(result.error);
  };

  const handleToggleAutoStart = async (next: boolean) => {
    if (savingAuto) return;
    setSavingAuto(true);
    setActionError(null);
    const result = await setCoreEnabled(next);
    setSavingAuto(false);
    if (result.ok) {
      setStatus(result.data);
      setAutoStart(result.data.enabled);
    } else {
      setActionError(result.error);
    }
  };

  const confirmRotate = async () => {
    if (rotating) return;
    setRotating(true);
    setActionError(null);
    const result = await rotateCoreToken();
    setRotating(false);
    setRotateOpen(false);
    if (result.ok) setMasked(result.data.masked);
    else setActionError(result.error);
  };

  const moveInChain = async (id: string, direction: -1 | 1) => {
    const index = chain.findIndex((item) => item.id === id);
    const neighbor = index >= 0 ? chain[index + direction] : undefined;
    if (!neighbor) return;
    setBusyId(id);
    setActionError(null);
    const result = await reorderProvider(id, neighbor.order);
    if (!result.ok) setActionError(result.error);
    const refreshed = await getCoreChain();
    if (refreshed.ok) setChain(refreshed.data);
    setBusyId(null);
  };

  const port = status?.port ?? 8765;
  const endpoint = `http://127.0.0.1:${port}/v1`;

  const snippet = useMemo(
    () =>
      JSON.stringify(
        {
          provider: {
            zentra: {
              npm: '@ai-sdk/openai-compatible',
              name: 'ZENTRA Core',
              options: {
                baseURL: endpoint,
                apiKey: '{env:ZENTRA_CORE_TOKEN}',
              },
              models: {
                '<modelo>': { name: '<nome do modelo>' },
              },
            },
          },
        },
        null,
        2,
      ),
    [endpoint],
  );

  const handleCopySnippet = async () => {
    setActionError(null);
    const ok = await copyText(snippet);
    if (ok) flashCopied('snippet');
    else setActionError('Não foi possível copiar o trecho para a área de transferência.');
  };

  const state = status?.state ?? 'stopped';
  const running = state === 'running';
  const stateLabel =
    state === 'running'
      ? tr('Em execução', 'Running')
      : state === 'error'
        ? tr('Erro', 'Error')
        : tr('Parado', 'Stopped');
  const stateClass =
    state === 'running'
      ? styles.stateRunning
      : state === 'error'
        ? styles.stateError
        : styles.stateStopped;

  return (
    <>
      <PanelHead
        title={tr('Roteamento', 'Routing')}
        description={tr(
          'O Core é o roteador local do ZENTRA. Aqui você inicia e para o Core, controla o token de acesso e confere a cadeia de provedores.',
          'The Core is ZENTRA’s local router. Here you start and stop the Core, manage the access token and check the provider chain.',
        )}
      />

      {loadError ? (
        <Notice
          tone="error"
          icon={<CircleAlert size={15} strokeWidth={2} aria-hidden="true" />}
        >
          {tr('Não foi possível carregar o estado do Core: ', 'Could not load the Core state: ')}
          {loadError}{' '}
          <button type="button" className={styles.inlineLink} onClick={() => void load(true)}>
            {tr('Tentar novamente', 'Try again')}
          </button>
        </Notice>
      ) : null}

      {actionError ? (
        <Notice
          tone="error"
          icon={<CircleAlert size={15} strokeWidth={2} aria-hidden="true" />}
        >
          {actionError}
        </Notice>
      ) : null}

      {loading ? (
        <Card title={tr('Estado do Core', 'Core state')}>
          <div className={styles.loadingRow} role="status">
            <Loader2 size={16} strokeWidth={2} className={styles.spin} aria-hidden="true" />
            <span>{tr('Carregando estado do Core…', 'Loading Core state…')}</span>
          </div>
        </Card>
      ) : (
        <>
          <Card
            title={tr('Estado do Core', 'Core state')}
            description={tr(
              'O Core é o roteador local do ZENTRA. Iniciar abre o servidor em 127.0.0.1:' + port + '.',
              'The Core is ZENTRA’s local router. Starting opens the server at 127.0.0.1:' + port + '.',
            )}
            aside={
              <span className={`${styles.stateChip} ${stateClass}`}>
                <span className={styles.stateDot} aria-hidden="true" />
                {stateLabel}
              </span>
            }
          >
            <div className={styles.stateBody}>
              {running && status?.addr ? (
                <div className={styles.addrRow}>
                  <span className={styles.addrLabel}>
                    {tr('Endereço ativo', 'Active address')}
                  </span>
                  <code className={styles.addr}>{status.addr}</code>
                </div>
              ) : null}

              {state === 'error' && status?.error ? (
                <p className={styles.errorText} role="alert">
                  {status.error}
                </p>
              ) : null}

              <div className={styles.actions}>
                {running ? (
                  <Button
                    variant="secondary"
                    disabled={busy}
                    icon={
                      busy ? (
                        <Loader2 size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                      ) : (
                        <Square size={13} strokeWidth={2.2} aria-hidden="true" />
                      )
                    }
                    onClick={() => void handleStop()}
                  >
                    {busy ? tr('Parando…', 'Stopping…') : tr('Parar Core', 'Stop Core')}
                  </Button>
                ) : (
                  <Button
                    variant="primary"
                    disabled={busy}
                    icon={
                      busy ? (
                        <Loader2 size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                      ) : (
                        <Play size={14} strokeWidth={2.2} aria-hidden="true" />
                      )
                    }
                    onClick={() => void handleStart()}
                  >
                    {busy ? tr('Iniciando…', 'Starting…') : tr('Iniciar Core', 'Start Core')}
                  </Button>
                )}
                <Button
                  variant="ghost"
                  disabled={busy || loading}
                  icon={<RefreshCw size={13} strokeWidth={2} aria-hidden="true" />}
                  onClick={() => void load()}
                  title={tr('Atualizar estado', 'Refresh state')}
                >
                  {tr('Atualizar', 'Refresh')}
                </Button>
              </div>

              <label className={styles.autoRow}>
                <input
                  type="checkbox"
                  checked={autoStart}
                  disabled={savingAuto || busy}
                  onChange={(event) => void handleToggleAutoStart(event.target.checked)}
                />
                <span>
                  <strong>
                    {tr(
                      'Iniciar o Core automaticamente ao abrir o ZENTRA',
                      'Start the Core automatically when ZENTRA opens',
                    )}
                  </strong>
                  <small>
                    {tr(
                      'Afeta a próxima abertura do aplicativo.',
                      'Affects the next time the application opens.',
                    )}
                  </small>
                </span>
              </label>
            </div>
          </Card>

          <Card
            title={tr('Token de acesso do Core', 'Core access token')}
            description={tr(
              'Este token autentica clientes no Core. Guarde-o como uma senha.',
              'This token authenticates clients on the Core. Keep it like a password.',
            )}
            aside={
              <span className={styles.keyIcon} aria-hidden="true">
                <KeyRound size={16} strokeWidth={1.9} />
              </span>
            }
          >
            <div className={styles.tokenRow}>
              <code className={styles.tokenValue} aria-label={tr('Token mascarado', 'Masked token')}>
                {masked ?? '…'}
              </code>
              <div className={styles.actions}>
                <Button
                  variant="secondary"
                  icon={
                    copied === 'token' ? (
                      <Check size={14} strokeWidth={2.2} aria-hidden="true" />
                    ) : (
                      <Copy size={14} strokeWidth={2} aria-hidden="true" />
                    )
                  }
                  onClick={() => void handleCopyToken()}
                >
                  {copied === 'token'
                    ? tr('Copiado!', 'Copied!')
                    : tr('Copiar token', 'Copy token')}
                </Button>
                <Button
                  variant="secondary"
                  icon={<RotateCcw size={14} strokeWidth={2} aria-hidden="true" />}
                  onClick={() => setRotateOpen(true)}
                >
                  {tr('Rotacionar token', 'Rotate token')}
                </Button>
              </div>
            </div>
            <p className={styles.inlineNote}>
              {tr(
                'O valor completo nunca é exibido na tela. Use o botão Copiar token para levá-lo à área de transferência.',
                'The full value is never shown on screen. Use Copy token to put it on the clipboard.',
              )}
            </p>
          </Card>

          <Card
            title={tr('Conectar um cliente', 'Connect a client')}
            description={tr(
              'Aponte o provedor para ' +
                endpoint +
                ' e informe o token como chave de acesso.',
              'Point the provider to ' +
                endpoint +
                ' and set the token as the access key.',
            )}
          >
            <div className={styles.snippetHead}>
              <span className={styles.snippetLabel}>
                {tr('Trecho pronto', 'Ready-to-use snippet')}
              </span>
              <Button
                variant="secondary"
                icon={
                  copied === 'snippet' ? (
                    <Check size={14} strokeWidth={2.2} aria-hidden="true" />
                  ) : (
                    <Copy size={14} strokeWidth={2} aria-hidden="true" />
                  )
                }
                onClick={() => void handleCopySnippet()}
              >
                {copied === 'snippet'
                  ? tr('Copiado!', 'Copied!')
                  : tr('Copiar trecho', 'Copy snippet')}
              </Button>
            </div>
            <pre className={styles.snippet}>{snippet}</pre>
            <p className={styles.inlineNote}>
              {tr(
                'O trecho lê o token da variável de ambiente ZENTRA_CORE_TOKEN. Defina essa variável no Windows com o valor copiado.',
                'The snippet reads the token from the ZENTRA_CORE_TOKEN environment variable. Set that variable on Windows to the copied value.',
              )}
            </p>
          </Card>

          <Card
            title={tr('Cadeia de provedores', 'Provider chain')}
            description={tr(
              'O Core usa a cadeia em ordem. Se o primeiro falhar (erro de conexão, 5xx, 429, 401/403), tenta o próximo.',
              'The Core uses the chain in order. If the first fails (connection error, 5xx, 429, 401/403), it tries the next.',
            )}
            aside={
              <span className={styles.countPill}>
                {chain.length} {chain.length === 1 ? tr('provedor', 'provider') : tr('provedores', 'providers')}
              </span>
            }
          >
            {chain.length === 0 ? (
              <div className={styles.chainEmpty}>
                <strong>
                  {tr('Nenhum provedor habilitado. Configure um em Provedores.', 'No provider enabled. Configure one in Providers.')}
                </strong>
                <p>
                  {tr(
                    'Só provedores habilitados participam da cadeia do Core.',
                    'Only enabled providers take part in the Core chain.',
                  )}
                </p>
                <Button
                  variant="primary"
                  onClick={() => goToSection('providers')}
                >
                  {tr('Ir para Provedores', 'Go to Providers')}
                </Button>
              </div>
            ) : (
              <ol className={styles.chainList}>
                {chain.map((provider, index) => {
                  const rowBusy = busyId === provider.id;
                  return (
                    <li key={provider.id} className={styles.chainItem}>
                      <span className={styles.chainOrder}>{index + 1}</span>
                      <span className={styles.chainText}>
                        <strong>{provider.name}</strong>
                        <code className={styles.chainUrl} title={provider.baseUrl}>
                          {provider.baseUrl}
                        </code>
                      </span>
                      <span className={styles.chainActions}>
                        <button
                          type="button"
                          className={styles.iconButton}
                          aria-label={tr(
                            `Mover ${provider.name} para cima`,
                            `Move ${provider.name} up`,
                          )}
                          title={tr('Mover para cima', 'Move up')}
                          disabled={busyId !== null || index === 0}
                          onClick={() => void moveInChain(provider.id, -1)}
                        >
                          <ArrowUp size={15} strokeWidth={2} aria-hidden="true" />
                        </button>
                        <button
                          type="button"
                          className={styles.iconButton}
                          aria-label={tr(
                            `Mover ${provider.name} para baixo`,
                            `Move ${provider.name} down`,
                          )}
                          title={tr('Mover para baixo', 'Move down')}
                          disabled={busyId !== null || index === chain.length - 1}
                          onClick={() => void moveInChain(provider.id, 1)}
                        >
                          {rowBusy ? (
                            <Loader2 size={15} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                          ) : (
                            <ArrowDown size={15} strokeWidth={2} aria-hidden="true" />
                          )}
                        </button>
                      </span>
                    </li>
                  );
                })}
              </ol>
            )}
          </Card>
        </>
      )}

      {rotateOpen ? (
        <Modal
          title={tr('Rotacionar token', 'Rotate token')}
          size="sm"
          onClose={() => {
            if (!rotating) setRotateOpen(false);
          }}
        >
          <div className={styles.confirmBody}>
            <p className={styles.confirmQuestion}>
              {tr(
                'Rotacionar invalida o token atual. Conexões ativas caem; copie o token novo para os clientes.',
                'Rotating invalidates the current token. Active connections drop; copy the new token to the clients.',
              )}
            </p>
          </div>
          <div className={styles.confirmFooter}>
            <Button
              variant="secondary"
              disabled={rotating}
              onClick={() => setRotateOpen(false)}
            >
              {tr('Cancelar', 'Cancel')}
            </Button>
            <Button
              variant="danger"
              disabled={rotating}
              icon={
                rotating ? (
                  <Loader2 size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                ) : (
                  <RotateCcw size={14} strokeWidth={2} aria-hidden="true" />
                )
              }
              onClick={() => void confirmRotate()}
            >
              {rotating
                ? tr('Rotacionando…', 'Rotating…')
                : tr('Rotacionar token', 'Rotate token')}
            </Button>
          </div>
        </Modal>
      ) : null}
    </>
  );
}
