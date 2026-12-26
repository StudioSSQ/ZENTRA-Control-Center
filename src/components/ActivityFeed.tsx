import { useEffect, useState } from 'react';
import {
  ArrowRight,
  CircleCheck,
  CircleX,
  Clock,
  Info,
  LoaderCircle,
  RefreshCw,
  TriangleAlert,
} from 'lucide-react';
import type { ActivityKind, LogEntry, LogsView } from '../types';
import styles from './ActivityFeed.module.css';

interface ActivityFeedProps {
  logs: LogsView | null;
  loaded: boolean;
  error: string | null;
  onRetry: () => void;
  onOpenDiagnostics: () => void;
  onOpenActivity?: () => void;
  limit?: number;
  domId?: string;
}

interface DisplayEvent {
  id: string;
  kind: ActivityKind;
  title: string;
  detail: string;
  time: string;
}

const KIND_META: Record<ActivityKind, { icon: typeof Info; className: string }> = {
  info: { icon: Info, className: styles.kindInfo },
  success: { icon: CircleCheck, className: styles.kindSuccess },
  warning: { icon: TriangleAlert, className: styles.kindWarning },
  danger: { icon: CircleX, className: styles.kindDanger },
};

// Nomes simples por operacao do registro local. Operacoes desconhecidas mantem
// o identificador tecnico para nao esconder diagnostico.
const EVENT_TITLES: Record<string, string> = {
  'core-started': 'Core iniciado',
  'core-start-failed': 'Falha ao iniciar o Core',
  'core-stopped': 'Core encerrado',
  'core-stop-failed': 'Falha ao encerrar o Core',
  'core-auto-start-ok': 'Core iniciado automaticamente',
  'core-auto-start-failed': 'Falha no início automático do Core',
  'core-request-ok': 'Requisição concluída',
  'core-fallback': 'Provedor reserva acionado',
  'provider-error': 'Falha no provedor',
  'auth-failed': 'Acesso recusado',
  'provider-test-connection': 'Teste de conexão do provedor',
  'core-provider-added': 'Provedor adicionado',
  'core-provider-updated': 'Provedor atualizado',
  'core-provider-removed': 'Provedor removido',
  'core-credential-set': 'Credencial salva',
  'core-credential-cleared': 'Credencial removida',
  'core-token-created': 'Token de acesso criado',
  'core-token-rotated': 'Token de acesso renovado',
};

function clockOf(timestamp: string, timestampMs: number): string {
  if (typeof timestamp === 'string' && timestamp.includes('T')) {
    const part = timestamp.slice(11, 16);
    if (/^\d{2}:\d{2}$/.test(part)) return part;
  }
  if (typeof timestampMs === 'number' && timestampMs > 0) {
    const date = new Date(timestampMs);
    return date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  }
  return '--:--';
}

function kindOf(level: string, result: string): ActivityKind {
  const lv = (level || '').toLowerCase();
  if (lv === 'error' || lv === 'fatal') return 'danger';
  if (lv === 'warn' || lv === 'warning') return 'warning';
  if ((result || '').toLowerCase() === 'success' || (result || '').toLowerCase() === 'ok') return 'success';
  return 'info';
}

function titleOf(entry: LogEntry): string {
  const mapped = EVENT_TITLES[entry.operation];
  if (mapped) return mapped;
  return entry.operation || entry.category || 'Evento de diagnóstico';
}

function toDisplay(logs: LogsView, limit: number): DisplayEvent[] {
  return logs.entries.slice(0, limit).map((entry, index) => {
    const detailParts = [entry.detail, entry.cause ? `Causa: ${entry.cause}` : ''].filter(Boolean);
    return {
      id: `${entry.timestampMs}-${index}`,
      kind: kindOf(entry.level, entry.result),
      title: titleOf(entry),
      detail:
        detailParts.length > 0
          ? detailParts.join(' ')
          : `Registro de ${entry.component || 'diagnóstico'}.`,
      time: clockOf(entry.timestamp, entry.timestampMs),
    };
  });
}

export function ActivityFeed({
  logs,
  loaded,
  error,
  onRetry,
  onOpenDiagnostics,
  onOpenActivity,
  limit = 4,
  domId = 'activity',
}: ActivityFeedProps) {
  const [events, setEvents] = useState<DisplayEvent[]>([]);

  useEffect(() => {
    if (!logs) {
      setEvents([]);
      return;
    }
    setEvents(toDisplay(logs, limit));
  }, [logs, limit]);

  const enabled = logs?.enabled === true;
  const tagText = !loaded ? 'Lendo registro' : enabled ? 'Diagnóstico ativo' : 'Diagnóstico desligado';
  const titleId = `${domId}-title`;

  const viewAll = onOpenActivity ? (
    <button type="button" className={styles.linkButton} onClick={onOpenActivity}>
      Ver Atividade completa
      <ArrowRight size={14} strokeWidth={2} aria-hidden="true" />
    </button>
  ) : null;

  const refresh = (
    <button type="button" className={styles.retryButton} onClick={onRetry}>
      <RefreshCw size={15} strokeWidth={2} aria-hidden="true" /> Atualizar
    </button>
  );

  return (
    <section id={domId} className={styles.card} aria-labelledby={titleId}>
      <div className={styles.header}>
        <div>
          <span className={styles.eyebrow}>Registro local</span>
          <h2 id={titleId}>Atividade recente</h2>
          <p>Eventos reais lidos do registro local de diagnóstico.</p>
        </div>
        <span className={`${styles.liveTag} ${!loaded ? styles.liveTagNeutral : enabled ? styles.liveTagOk : styles.liveTagWarn}`}>
          {tagText}
        </span>
      </div>

      {!loaded ? (
        <p className={styles.footnote}>
          <LoaderCircle size={14} strokeWidth={2} aria-hidden="true" /> Lendo o registro local…
        </p>
      ) : error ? (
        <div className={styles.footerRow}>
          <p className={styles.footnote} role="status">
            Não foi possível ler o registro local de diagnóstico. {error}
          </p>
          <div className={styles.footerActions}>
            {viewAll}
            {refresh}
          </div>
        </div>
      ) : !enabled ? (
        <div className={styles.footerRow}>
          <p className={styles.footnote}>
            <strong>Diagnóstico desligado.</strong> Ative o diagnóstico em Configurações para registrar e
            acompanhar eventos reais.
          </p>
          <div className={styles.footerActions}>
            {viewAll}
            <button type="button" className={styles.retryButton} onClick={onOpenDiagnostics}>
              Abrir Configurações
            </button>
          </div>
        </div>
      ) : events.length === 0 ? (
        <div className={styles.footerRow}>
          <p className={styles.footnote}>
            <strong>Nenhuma atividade recente.</strong> O Core ainda não registrou eventos.
          </p>
          <div className={styles.footerActions}>
            {viewAll}
            {refresh}
          </div>
        </div>
      ) : (
        <>
          <ol className={styles.list} aria-live="polite">
            {events.map((event) => {
              const meta = KIND_META[event.kind];
              const Icon = meta.icon;
              return (
                <li key={event.id} className={styles.item}>
                  <span className={`${styles.iconWrap} ${meta.className}`}>
                    <Icon size={16} strokeWidth={2} aria-hidden="true" />
                  </span>
                  <div className={styles.content}>
                    <div className={styles.itemTop}>
                      <strong>{event.title}</strong>
                      <time className={styles.time}>
                        <Clock size={12} strokeWidth={1.9} aria-hidden="true" />
                        {event.time}
                      </time>
                    </div>
                    <p>{event.detail}</p>
                  </div>
                </li>
              );
            })}
          </ol>
          <div className={styles.footerRow}>
            <p className={styles.footnote}>Até {limit} eventos mais recentes do registro local.</p>
            <div className={styles.footerActions}>
              {viewAll}
              {refresh}
            </div>
          </div>
        </>
      )}
    </section>
  );
}
