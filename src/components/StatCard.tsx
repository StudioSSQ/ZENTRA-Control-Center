import type { ReactNode } from 'react';
import type { LucideIcon } from 'lucide-react';
import styles from './StatCard.module.css';

interface StatCardProps {
  icon: LucideIcon;
  label: string;
  value: number | string | ReactNode;
  hint: string;
  tooltip?: string;
}

export function StatCard({ icon: Icon, label, value, hint, tooltip }: StatCardProps) {
  const isText = typeof value === 'string';
  return (
    <article className={styles.card} title={tooltip}>
      <div className={styles.top}>
        <span className={styles.label}>{label}</span>
        <span className={styles.iconWrap}>
          <Icon size={17} strokeWidth={1.9} aria-hidden="true" />
        </span>
      </div>
      <strong className={styles.value} style={isText ? { fontSize: 16 } : undefined}>
        {value}
      </strong>
      <span className={styles.hint}>{hint}</span>
    </article>
  );
}
