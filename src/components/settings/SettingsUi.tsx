import type { ButtonHTMLAttributes, ReactNode } from 'react';
import { CircleHelp } from 'lucide-react';
import type { Language } from '../../types';
import { useSettings } from './SettingsContext';
import styles from './Settings.module.css';

export function PanelHead({ title, description }: { title: string; description: string }) {
  return (
    <header className={styles.panelHead}>
      <h2>{title}</h2>
      <p>{description}</p>
    </header>
  );
}

export function Card({
  title,
  description,
  children,
  aside,
}: {
  title: string;
  description?: string;
  children: ReactNode;
  aside?: ReactNode;
}) {
  return (
    <section className={styles.card}>
      <div className={styles.cardHead}>
        <div>
          <h3>{title}</h3>
          {description ? <p>{description}</p> : null}
        </div>
        {aside ? <div className={styles.cardAside}>{aside}</div> : null}
      </div>
      <div className={styles.cardBody}>{children}</div>
    </section>
  );
}

export function SettingRow({
  title,
  description,
  help,
  children,
  vertical = false,
}: {
  title: string;
  description?: string;
  help?: string;
  children?: ReactNode;
  vertical?: boolean;
}) {
  return (
    <div className={`${styles.settingRow} ${vertical ? styles.settingRowVertical : ''}`}>
      <div className={styles.settingText}>
        <div className={styles.settingTitle}>
          <span>{title}</span>
          {help ? <HelpTip text={help} /> : null}
        </div>
        {description ? <p>{description}</p> : null}
      </div>
      {children ? <div className={styles.settingControl}>{children}</div> : null}
    </div>
  );
}

export function HelpTip({ text }: { text: string }) {
  const { bundle } = useSettings();
  if (!bundle.general.showTooltips) return null;
  return (
    <span className={styles.helpTip} title={text} aria-label={text} role="img">
      <CircleHelp size={13} strokeWidth={1.9} aria-hidden="true" />
    </span>
  );
}

export function Toggle({
  checked,
  onChange,
  disabled = false,
  label,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  label: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      className={`${styles.toggle} ${checked ? styles.toggleOn : ''}`}
      disabled={disabled}
      onClick={() => onChange(!checked)}
    >
      <span className={styles.toggleKnob} aria-hidden="true" />
    </button>
  );
}

export type PillTone = 'ok' | 'warn' | 'error' | 'info' | 'muted';

export function StatusPill({ tone, children }: { tone: PillTone; children: ReactNode }) {
  const toneClass =
    tone === 'ok'
      ? styles.pillOk
      : tone === 'warn'
        ? styles.pillWarn
        : tone === 'error'
          ? styles.pillError
          : tone === 'info'
            ? styles.pillInfo
            : styles.pillMuted;
  return <span className={`${styles.pill} ${toneClass}`}>{children}</span>;
}

export function Notice({
  tone = 'info',
  icon,
  children,
}: {
  tone?: 'info' | 'ok' | 'warn' | 'error';
  icon?: ReactNode;
  children: ReactNode;
}) {
  const toneClass =
    tone === 'ok'
      ? styles.noticeOk
      : tone === 'warn'
        ? styles.noticeWarn
        : tone === 'error'
          ? styles.noticeError
          : styles.noticeInfo;
  return (
    <div className={`${styles.notice} ${toneClass}`} role={tone === 'error' ? 'alert' : 'status'}>
      {icon ? <span className={styles.noticeIcon}>{icon}</span> : null}
      <div className={styles.noticeBody}>{children}</div>
    </div>
  );
}

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: 'primary' | 'secondary' | 'danger' | 'ghost';
  icon?: ReactNode;
}

export function Button({ variant = 'secondary', icon, children, className, ...rest }: ButtonProps) {
  const variantClass =
    variant === 'primary'
      ? styles.buttonPrimary
      : variant === 'danger'
        ? styles.buttonDanger
        : variant === 'ghost'
          ? styles.buttonGhost
          : styles.buttonSecondary;
  return (
    <button type="button" className={`${styles.button} ${variantClass} ${className ?? ''}`} {...rest}>
      {icon ? <span className={styles.buttonIcon}>{icon}</span> : null}
      {children}
    </button>
  );
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function formatDateTime(ms: number, lang: Language): string {
  try {
    return new Date(ms).toLocaleString(lang === 'en' ? 'en-US' : 'pt-BR', {
      day: '2-digit',
      month: '2-digit',
      year: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
  } catch {
    return '—';
  }
}

export function formatIso(iso: string, lang: Language): string {
  const ms = Date.parse(iso);
  if (Number.isNaN(ms)) return iso;
  return formatDateTime(ms, lang);
}
