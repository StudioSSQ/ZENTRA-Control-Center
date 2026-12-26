import { useEffect, useRef, useState } from 'react';
import { Check, Copy, Cpu, Layers, Radio, WifiOff } from 'lucide-react';
import { copyText } from '../lib/prototypeBridge';
import type { CoreStatusView } from '../types';
import styles from './CoreCard.module.css';

interface CoreCardProps {
  status: CoreStatusView | null;
  loading: boolean;
  error: string | null;
  version: string;
  nativeLabel: string;
  onOpenRouting: () => void;
}

type ChipState = 'loading' | 'running' | 'stopped' | 'error';

export function CoreCard({
  status,
  loading,
  error,
  version,
  nativeLabel,
  onOpenRouting,
}: CoreCardProps) {
  const [copyState, setCopyState] = useState<'idle' | 'ok' | 'error'>('idle');
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const running = status?.state === 'running';
  const chipState: ChipState = loading
    ? 'loading'
    : status === null
      ? 'error'
      : status.state === 'error'
        ? 'error'
        : running
          ? 'running'
          : 'stopped';
  const chipLabel =
    chipState === 'loading'
      ? 'Verificando…'
      : chipState === 'running'
        ? 'Em execução'
        : chipState === 'error'
          ? 'Erro'
          : 'Parado';
  const chipClass =
    chipState === 'running'
      ? styles.stateRunning
      : chipState === 'error'
        ? styles.stateError
        : chipState === 'stopped'
          ? styles.stateStopped
          : styles.stateLoading;
  const endpoint = status ? `http://127.0.0.1:${status.port}/v1` : '';
  const problem = status?.error || error;

  const handleCopy = async () => {
    if (!endpoint) return;
    const ok = await copyText(endpoint);
    setCopyState(ok ? 'ok' : 'error');
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => setCopyState('idle'), 2000);
  };

  return (
    <section className={styles.card} aria-labelledby="core-card-title">
      <div className={styles.topRow}>
        <div className={styles.identity}>
          <div className={styles.coreIcon}>
            <Radio size={22} strokeWidth={1.9} aria-hidden="true" />
          </div>
          <div>
            <h2 id="core-card-title">ZENTRA Core</h2>
            <p>Roteador local do ZENTRA.</p>
          </div>
        </div>
        <span className={`${styles.stateChip} ${chipClass}`} role="status">
          <span className={styles.stateDot} aria-hidden="true" />
          {chipLabel}
        </span>
      </div>

      {running ? (
        <>
          <div className={styles.endpointRow}>
            <div className={styles.endpointBox}>
              <span className={styles.endpointLabel}>Endpoint ativo</span>
              <code>{endpoint}</code>
            </div>
            <button
              type="button"
              className={`${styles.copyButton} ${copyState === 'ok' ? styles.copyOk : ''}`}
              onClick={() => void handleCopy()}
            >
              {copyState === 'ok' ? (
                <Check size={15} strokeWidth={2.2} aria-hidden="true" />
              ) : (
                <Copy size={15} strokeWidth={2} aria-hidden="true" />
              )}
              {copyState === 'ok'
                ? 'Copiado'
                : copyState === 'error'
                  ? 'Falha ao copiar'
                  : 'Copiar endpoint'}
            </button>
          </div>
          <p className={styles.copyHint} aria-live="polite">
            {copyState === 'ok'
              ? 'Endpoint copiado para a área de transferência.'
              : copyState === 'error'
                ? 'Não foi possível copiar automaticamente. Selecione o endereço acima.'
                : 'Endereço usado pelos aplicativos conectados ao Core.'}
          </p>
        </>
      ) : (
        <>
          <div className={styles.endpointRow}>
            <div className={styles.endpointBox}>
              <span className={styles.endpointLabel}>Endpoint do Core</span>
              <span className={styles.endpointOff}>
                {loading ? 'Consultando o Core…' : 'Core não está em execução.'}
              </span>
            </div>
            {!loading ? (
              <button type="button" className={styles.routingButton} onClick={onOpenRouting}>
                Ir para Roteamento
              </button>
            ) : null}
          </div>
          {!loading && problem ? (
            <p className={styles.errorText} role="alert">
              {problem}
            </p>
          ) : (
            <p className={styles.copyHint}>
              {loading
                ? 'Lendo o estado atual do Core.'
                : 'Inicie o Core em Configurações → Roteamento para usar o roteador local.'}
            </p>
          )}
        </>
      )}

      <div className={styles.metaGrid}>
        <div className={styles.metaItem}>
          <Layers size={16} strokeWidth={1.9} aria-hidden="true" />
          <div>
            <span>Versão do Core</span>
            <strong>{version}</strong>
          </div>
        </div>
        <div className={styles.metaItem}>
          <Cpu size={16} strokeWidth={1.9} aria-hidden="true" />
          <div>
            <span>Camada nativa</span>
            <strong>{nativeLabel}</strong>
          </div>
        </div>
        <div className={styles.metaItem}>
          <WifiOff size={16} strokeWidth={1.9} aria-hidden="true" />
          <div>
            <span>Rede e credenciais</span>
            <strong>
              {running
                ? 'Somente local'
                : chipState === 'error'
                  ? 'Core com erro'
                  : chipState === 'loading'
                    ? 'Verificando…'
                    : 'Core parado'}
            </strong>
          </div>
        </div>
      </div>
    </section>
  );
}
