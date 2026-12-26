import { useCallback, useEffect, useState } from 'react';
import { CircleAlert, Sparkles, X } from 'lucide-react';
import { dismissWhatsNew } from '../../lib/prototypeBridge';
import type { Language } from '../../types';
import { WhatsNewHistory } from './WhatsNewHistory';
import styles from './WhatsNew.module.css';

interface WhatsNewDialogProps {
  lang: Language;
  initialDisabled: boolean;
  onClose: () => void;
  onSaved: () => Promise<unknown> | unknown;
}

export function WhatsNewDialog({
  lang,
  initialDisabled,
  onClose,
  onSaved,
}: WhatsNewDialogProps) {
  const tr = (pt: string, en: string) => (lang === 'en' ? en : pt);
  const [disabled, setDisabled] = useState(initialDisabled);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const saveAndClose = useCallback(async () => {
    if (saving) return;
    setSaving(true);
    setError(null);
    const result = await dismissWhatsNew(disabled);
    if (!result.ok) {
      setSaving(false);
      setError(result.error);
      return;
    }
    await onSaved();
    setSaving(false);
    onClose();
  }, [disabled, onClose, onSaved, saving]);

  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        void saveAndClose();
      }
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [saveAndClose]);

  return (
    <div
      className={styles.overlay}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) void saveAndClose();
      }}
    >
      <div
        className={styles.dialog}
        role="dialog"
        aria-modal="true"
        aria-labelledby="whats-new-dialog-title"
        tabIndex={-1}
      >
        <header className={styles.dialogHead}>
          <div className={styles.dialogTitleRow}>
            <span className={styles.iconBadge}>
              <Sparkles size={18} strokeWidth={1.9} aria-hidden="true" />
            </span>
            <div>
              <h2 id="whats-new-dialog-title">
                {tr('Novidades do ZENTRA', 'What’s New in ZENTRA')}
              </h2>
              <p>{tr('Histórico de versões e mudanças principais.', 'Version history and main changes.')}</p>
            </div>
          </div>
          <button
            type="button"
            className={styles.closeButton}
            onClick={() => void saveAndClose()}
            disabled={saving}
            aria-label={tr('Fechar', 'Close')}
          >
            <X size={18} strokeWidth={2} aria-hidden="true" />
          </button>
        </header>

        <div className={styles.dialogBody}>
          <WhatsNewHistory lang={lang} />
        </div>

        {error ? (
          <p className={styles.error} role="alert">
            <CircleAlert size={15} strokeWidth={2} aria-hidden="true" />
            <span>{error}</span>
          </p>
        ) : null}

        <footer className={styles.dialogFooter}>
          <label className={styles.checkboxLabel}>
            <input
              type="checkbox"
              checked={disabled}
              disabled={saving}
              onChange={(event) => setDisabled(event.target.checked)}
            />
            <span>
              {tr(
                'Não mostrar novidades automaticamente nas próximas versões',
                'Do not show What’s New automatically in future versions',
              )}
            </span>
          </label>
          <button
            type="button"
            className={styles.primaryButton}
            onClick={() => void saveAndClose()}
            disabled={saving}
          >
            {saving ? tr('Salvando…', 'Saving…') : tr('Fechar', 'Close')}
          </button>
        </footer>
      </div>
    </div>
  );
}
