import { useCallback, useEffect, useId, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  CircleAlert,
  Info,
  Loader2,
  Pencil,
  Plug,
  Plus,
  Power,
  RefreshCw,
  ServerOff,
  Trash2,
} from 'lucide-react';
import { ConfirmModal } from './ConfirmModal';
import { ProviderModal } from './ProviderModal';
import {
  listProviders,
  removeProvider,
  reorderProvider,
  setProviderEnabled,
  testProviderConnection,
} from '../lib/prototypeBridge';
import type { ProviderView } from '../types';
import styles from './ProviderTable.module.css';

type DialogState =
  | { mode: 'add' }
  | { mode: 'edit'; provider: ProviderView }
  | { mode: 'remove'; provider: ProviderView }
  | null;

function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return '?';
  return parts
    .slice(0, 2)
    .map((part) => part[0]?.toUpperCase() ?? '')
    .join('');
}

export function ProviderTable() {
  const titleId = useId();
  const [providers, setProviders] = useState<ProviderView[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [testingId, setTestingId] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<
    Record<string, { ok: boolean; text: string }>
  >({});
  const [dialog, setDialog] = useState<DialogState>(null);

  const load = useCallback(async (showSpinner = false) => {
    if (showSpinner) setLoading(true);
    const result = await listProviders();
    if (result.ok) {
      setProviders(result.data);
      setError(null);
    } else {
      setError(result.error);
    }
    setLoading(false);
  }, []);

  useEffect(() => {
    void load(true);
  }, [load]);

  const move = async (id: string, direction: -1 | 1) => {
    const index = providers.findIndex((item) => item.id === id);
    const neighbor = index >= 0 ? providers[index + direction] : undefined;
    if (!neighbor) return;
    setBusyId(id);
    setActionError(null);
    const result = await reorderProvider(id, neighbor.order);
    if (result.ok) setProviders(result.data);
    else setActionError(result.error);
    setBusyId(null);
  };

  const toggleEnabled = async (provider: ProviderView) => {
    setBusyId(provider.id);
    setActionError(null);
    const result = await setProviderEnabled(provider.id, !provider.enabled);
    if (result.ok) {
      const updated = result.data;
      setProviders((previous) => previous.map((item) => (item.id === updated.id ? updated : item)));
    } else {
      setActionError(result.error);
    }
    setBusyId(null);
  };

  const testConnection = async (provider: ProviderView) => {
    if (testingId !== null) return;
    setTestingId(provider.id);
    setActionError(null);
    const result = await testProviderConnection(provider.id);
    if (!result.ok) {
      setActionError(result.error);
      setTestingId(null);
      return;
    }
    const data = result.data;
    let feedback: { ok: boolean; text: string };
    if (data.ok) {
      const count = data.modelsCount ?? 0;
      const names = data.modelsSample ?? [];
      const more = count > names.length;
      const shown = names.slice(0, 3);
      const suffix = names.length > shown.length || more ? '…' : '';
      const sampleText = shown.length > 0 ? ` (${shown.join(', ')}${suffix})` : '';
      feedback = {
        ok: true,
        text: `Conexão ok — ${count} ${count === 1 ? 'modelo encontrado' : 'modelos encontrados'}${sampleText}`,
      };
    } else {
      const code = data.status !== null ? ` (${data.status})` : '';
      feedback = {
        ok: false,
        text: `${data.error ?? 'Falha no teste de conexão.'}${code}`,
      };
    }
    setTestResults((previous) => ({ ...previous, [provider.id]: feedback }));
    setTestingId(null);
  };

  const confirmRemove = async (provider: ProviderView) => {
    setBusyId(provider.id);
    setActionError(null);
    const result = await removeProvider(provider.id);
    setBusyId(null);
    setDialog(null);
    if (!result.ok) setActionError(result.error);
    await load();
  };

  const busy = busyId !== null || loading;
  const testing = testingId !== null;

  return (
    <section className={styles.card} aria-labelledby={titleId}>
      <div className={styles.header}>
        <div>
          <span className={styles.eyebrow}>ZENTRA Core</span>
          <h2 id={titleId}>Provedores</h2>
          <p>
            Provedores configurados para o Core. A ordem define a cadeia: o primeiro provedor
            habilitado atende primeiro.
          </p>
        </div>
        <span className={styles.count}>
          {providers.length} {providers.length === 1 ? 'provedor' : 'provedores'}
        </span>
      </div>

      <div className={styles.toolbar} role="toolbar" aria-label="Ações dos provedores">
        <button
          type="button"
          className={styles.primaryButton}
          onClick={() => setDialog({ mode: 'add' })}
          disabled={loading}
        >
          <Plus size={15} strokeWidth={2.2} aria-hidden="true" />
          Adicionar
        </button>
      </div>

      {actionError ? (
        <div className={styles.alert} role="alert">
          <CircleAlert size={15} strokeWidth={2} aria-hidden="true" />
          <span>{actionError}</span>
        </div>
      ) : null}

      {loading ? (
        <div className={styles.loading} role="status">
          <Loader2 size={18} strokeWidth={2} className={styles.spin} aria-hidden="true" />
          <span>Carregando provedores…</span>
        </div>
      ) : error ? (
        <div className={styles.empty}>
          <div className={styles.emptyIcon}>
            <ServerOff size={24} strokeWidth={1.8} aria-hidden="true" />
          </div>
          <strong>Não foi possível carregar os provedores</strong>
          <p>{error}</p>
          <button type="button" className={styles.primaryButton} onClick={() => void load(true)}>
            <RefreshCw size={14} strokeWidth={2} aria-hidden="true" />
            Tentar novamente
          </button>
        </div>
      ) : providers.length === 0 ? (
        <div className={styles.empty}>
          <div className={styles.emptyIcon}>
            <ServerOff size={24} strokeWidth={1.8} aria-hidden="true" />
          </div>
          <strong>Nenhum provedor configurado. Adicione um para começar.</strong>
          <p>
            Informe o nome e o endereço do provedor. A credencial é opcional e pode ser adicionada
            depois.
          </p>
          <button
            type="button"
            className={styles.primaryButton}
            onClick={() => setDialog({ mode: 'add' })}
          >
            <Plus size={15} strokeWidth={2.2} aria-hidden="true" />
            Adicionar
          </button>
        </div>
      ) : (
        <div className={styles.tableWrap}>
          <table className={styles.table}>
            <thead>
              <tr>
                <th scope="col">Provedor</th>
                <th scope="col">Endereço base</th>
                <th scope="col">Ordem</th>
                <th scope="col">Estado</th>
                <th scope="col" className={styles.actionsHead}>
                  Ações
                </th>
              </tr>
            </thead>
            <tbody>
              {providers.map((provider, index) => {
                const rowBusy = busyId === provider.id;
                return (
                  <tr key={provider.id}>
                    <td>
                      <div className={styles.providerCell}>
                        <span className={styles.avatar} aria-hidden="true">
                          {initials(provider.name)}
                        </span>
                        <span className={styles.providerName} title={provider.name}>
                          {provider.name}
                        </span>
                      </div>
                    </td>
                    <td>
                      <code className={styles.baseUrl} title={provider.baseUrl}>
                        {provider.baseUrl}
                      </code>
                    </td>
                    <td>
                      <span className={styles.orderCell}>{provider.order}</span>
                    </td>
                    <td>
                      <div className={styles.statusCell}>
                        <span
                          className={`${styles.badge} ${
                            provider.enabled ? styles.badgeEnabled : styles.badgeDisabled
                          }`}
                        >
                          {provider.enabled ? 'Habilitado' : 'Desabilitado'}
                        </span>
                        <span
                          className={`${styles.badge} ${
                            provider.hasCredential
                              ? styles.badgeCredential
                              : styles.badgeNoCredential
                          }`}
                        >
                          {provider.hasCredential ? 'Com credencial' : 'Sem credencial'}
                        </span>
                        {testResults[provider.id] ? (
                          <span
                            className={`${styles.testNote} ${
                              testResults[provider.id].ok ? styles.testOk : styles.testFail
                            }`}
                            role="status"
                          >
                            {testResults[provider.id].text}
                          </span>
                        ) : null}
                      </div>
                    </td>
                    <td>
                      <div className={styles.rowActions}>
                        <button
                          type="button"
                          className={styles.iconButton}
                          aria-label={`Mover ${provider.name} para cima`}
                          title="Mover para cima"
                          disabled={busy || index === 0}
                          onClick={() => void move(provider.id, -1)}
                        >
                          <ArrowUp size={15} strokeWidth={2} aria-hidden="true" />
                        </button>
                        <button
                          type="button"
                          className={styles.iconButton}
                          aria-label={`Mover ${provider.name} para baixo`}
                          title="Mover para baixo"
                          disabled={busy || index === providers.length - 1}
                          onClick={() => void move(provider.id, 1)}
                        >
                          <ArrowDown size={15} strokeWidth={2} aria-hidden="true" />
                        </button>
                        <button
                          type="button"
                          className={styles.iconButton}
                          aria-label={
                            provider.enabled
                              ? `Desabilitar ${provider.name}`
                              : `Habilitar ${provider.name}`
                          }
                          title={provider.enabled ? 'Desabilitar' : 'Habilitar'}
                          disabled={busy}
                          onClick={() => void toggleEnabled(provider)}
                        >
                          {rowBusy ? (
                            <Loader2 size={15} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                          ) : (
                            <Power size={15} strokeWidth={2} aria-hidden="true" />
                          )}
                        </button>
                        <button
                          type="button"
                          className={styles.iconButton}
                          aria-label={`Testar conexão de ${provider.name}`}
                          title="Testar conexão"
                          disabled={busy || testing}
                          onClick={() => void testConnection(provider)}
                        >
                          {testingId === provider.id ? (
                            <Loader2 size={15} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                          ) : (
                            <Plug size={15} strokeWidth={2} aria-hidden="true" />
                          )}
                        </button>
                        <button
                          type="button"
                          className={styles.iconButton}
                          aria-label={`Editar ${provider.name}`}
                          title="Editar provedor"
                          disabled={busy}
                          onClick={() => setDialog({ mode: 'edit', provider })}
                        >
                          <Pencil size={15} strokeWidth={2} aria-hidden="true" />
                        </button>
                        <button
                          type="button"
                          className={styles.iconButton}
                          aria-label={`Remover ${provider.name}`}
                          title="Remover provedor"
                          disabled={busy}
                          onClick={() => setDialog({ mode: 'remove', provider })}
                        >
                          <Trash2 size={15} strokeWidth={2} aria-hidden="true" />
                        </button>
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      <div className={styles.footnote}>
        <Info size={14} strokeWidth={1.9} aria-hidden="true" />
        <span>
          Os provedores ficam salvos neste computador. A credencial, quando existe, é guardada com
          a proteção do Windows e não é exibida depois de salva.
        </span>
      </div>

      {dialog?.mode === 'add' ? (
        <ProviderModal
          mode="add"
          onClose={() => setDialog(null)}
          onSaved={() => void load()}
        />
      ) : null}

      {dialog?.mode === 'edit' ? (
        <ProviderModal
          mode="edit"
          initial={dialog.provider}
          onClose={() => setDialog(null)}
          onSaved={() => void load()}
        />
      ) : null}

      {dialog?.mode === 'remove' ? (
        <ConfirmModal
          name={dialog.provider.name}
          busy={busyId === dialog.provider.id}
          onCancel={() => setDialog(null)}
          onConfirm={() => void confirmRemove(dialog.provider)}
        />
      ) : null}
    </section>
  );
}
