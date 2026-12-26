import { AlertTriangle } from 'lucide-react';
import { Modal } from './Modal';
import styles from './ConfirmModal.module.css';

interface ConfirmModalProps {
  name: string;
  busy?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}

export function ConfirmModal({ name, busy = false, onCancel, onConfirm }: ConfirmModalProps) {
  return (
    <Modal
      title="Remover provedor"
      size="sm"
      onClose={() => {
        if (!busy) onCancel();
      }}
    >
      <div className={styles.body}>
        <div className={styles.iconWrap}>
          <AlertTriangle size={20} strokeWidth={1.9} aria-hidden="true" />
        </div>
        <div>
          <p className={styles.question}>
            Remover <strong>{name}</strong>? O provedor deixa a cadeia do Core.
          </p>
          <p className={styles.note}>
            A credencial guardada para este provedor também é removida. Esta ação não pode ser
            desfeita.
          </p>
        </div>
      </div>
      <div className={styles.footer}>
        <button type="button" className={styles.secondaryButton} onClick={onCancel} disabled={busy}>
          Cancelar
        </button>
        <button type="button" className={styles.dangerButton} onClick={onConfirm} disabled={busy}>
          {busy ? 'Removendo…' : 'Remover'}
        </button>
      </div>
    </Modal>
  );
}
