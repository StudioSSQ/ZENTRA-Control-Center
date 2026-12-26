import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { ArrowRight, Loader2, Plus, Trash2 } from 'lucide-react';
import { Modal } from './Modal';
import {
  addProvider,
  clearProviderCredential,
  removeProvider,
  setProviderCredential,
  setProviderEnabled,
  updateProvider,
} from '../lib/prototypeBridge';
import type { ProviderView } from '../types';
import styles from './ProviderModal.module.css';

interface ProviderModalProps {
  mode: 'add' | 'edit';
  initial?: ProviderView;
  onClose: () => void;
  onSaved: () => void;
}

interface FieldErrors {
  name?: string;
  baseUrl?: string;
  credential?: string;
  aliases?: string;
  form?: string;
}

interface AliasRow {
  alias: string;
  model: string;
}

const URL_PATTERN = /^https?:\/\/[^\s]+$/i;

export function ProviderModal({ mode, initial, onClose, onSaved }: ProviderModalProps) {
  const fieldId = useId();
  const nameRef = useRef<HTMLInputElement>(null);
  const isEdit = mode === 'edit';
  const [name, setName] = useState(initial?.name ?? '');
  const [baseUrl, setBaseUrl] = useState(initial?.baseUrl ?? '');
  const [enabled, setEnabled] = useState(initial?.enabled ?? true);
  const [credential, setCredential] = useState('');
  const [hasCredential, setHasCredential] = useState(initial?.hasCredential ?? false);
  const [aliases, setAliases] = useState<AliasRow[]>(() =>
    Object.entries(initial?.modelAliases ?? {}).map(([alias, model]) => ({ alias, model })),
  );
  const [errors, setErrors] = useState<FieldErrors>({});
  const [saving, setSaving] = useState(false);
  const [clearing, setClearing] = useState(false);

  useEffect(() => {
    nameRef.current?.focus();
  }, []);

  const handleSubmit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (saving || clearing) return;

    const trimmedName = name.trim();
    const trimmedUrl = baseUrl.trim();
    const nextErrors: FieldErrors = {};
    if (!trimmedName) nextErrors.name = 'Informe o nome do provedor.';
    if (!trimmedUrl) nextErrors.baseUrl = 'Informe a URL base do provedor.';
    else if (!URL_PATTERN.test(trimmedUrl)) {
      nextErrors.baseUrl = 'Use um endereço que comece com http:// ou https://.';
    }
    const aliasMap: Record<string, string> = {};
    for (const row of aliases) {
      const alias = row.alias.trim();
      const model = row.model.trim();
      if (!alias && !model) continue;
      if (!alias || !model) {
        nextErrors.aliases = 'Preencha o alias e o modelo real, ou remova a linha.';
        break;
      }
      if (aliasMap[alias] !== undefined) {
        nextErrors.aliases = `Alias repetido: "${alias}".`;
        break;
      }
      aliasMap[alias] = model;
    }
    setErrors(nextErrors);
    if (nextErrors.name || nextErrors.baseUrl || nextErrors.aliases) return;

    const secret = credential.trim();
    setSaving(true);

    if (!isEdit) {
      const created = await addProvider({
        name: trimmedName,
        baseUrl: trimmedUrl,
        modelAliases: aliasMap,
      });
      if (!created.ok) {
        setSaving(false);
        setErrors({ form: created.error });
        return;
      }
      const newId = created.data.id;
      let failure: string | null = null;
      if (!enabled) {
        const res = await setProviderEnabled(newId, false);
        if (!res.ok) failure = res.error;
      }
      if (!failure && secret) {
        const res = await setProviderCredential(newId, secret);
        if (!res.ok) failure = res.error;
      }
      if (failure) {
        // Desfaz o cadastro para o usuario corrigir sem deixar registro parcial.
        await removeProvider(newId);
        setSaving(false);
        setCredential('');
        setErrors({ form: `Não foi possível concluir o cadastro: ${failure}` });
        onSaved();
        return;
      }
      setSaving(false);
      setCredential('');
      onSaved();
      onClose();
      return;
    }

    const provider = initial;
    if (!provider) {
      setSaving(false);
      setErrors({ form: 'Provedor não informado para edição.' });
      return;
    }
    const updated = await updateProvider(provider.id, {
      name: trimmedName,
      baseUrl: trimmedUrl,
      modelAliases: aliasMap,
    });
    if (!updated.ok) {
      setSaving(false);
      setErrors({ form: updated.error });
      return;
    }
    let failure: string | null = null;
    if (enabled !== provider.enabled) {
      const res = await setProviderEnabled(provider.id, enabled);
      if (!res.ok) failure = res.error;
    }
    if (!failure && secret) {
      const res = await setProviderCredential(provider.id, secret);
      if (!res.ok) failure = res.error;
    }
    setSaving(false);
    setCredential('');
    if (failure) {
      setErrors({ form: `O provedor foi atualizado, mas uma alteração não foi salva: ${failure}` });
      onSaved();
      return;
    }
    onSaved();
    onClose();
  };

  const handleClearCredential = async () => {
    if (!initial || saving || clearing) return;
    setClearing(true);
    setErrors({});
    const result = await clearProviderCredential(initial.id);
    setClearing(false);
    if (!result.ok) {
      setErrors({ credential: result.error });
      return;
    }
    setHasCredential(false);
    setCredential('');
    onSaved();
    onClose();
  };

  const locked = saving || clearing;

  return (
    <Modal
      title={isEdit ? 'Editar provedor' : 'Adicionar provedor'}
      description={
        isEdit
          ? 'Altere nome, endereço ou credencial do provedor configurado no Core.'
          : 'O provedor é gravado neste computador e usado pelo Core.'
      }
      onClose={() => {
        if (!locked) onClose();
      }}
    >
      <form className={styles.form} onSubmit={handleSubmit} noValidate>
        <div className={styles.fields}>
          <div className={styles.field}>
            <label htmlFor={`${fieldId}-name`}>Nome do provedor</label>
            <input
              ref={nameRef}
              id={`${fieldId}-name`}
              type="text"
              value={name}
              onChange={(event) => {
                setName(event.target.value);
                setErrors((previous) => ({ ...previous, name: undefined, form: undefined }));
              }}
              placeholder="Ex.: Meu provedor local"
              autoComplete="off"
              aria-invalid={errors.name ? 'true' : undefined}
              aria-describedby={errors.name ? `${fieldId}-name-error` : undefined}
              className={errors.name ? styles.inputError : undefined}
            />
            {errors.name ? (
              <p id={`${fieldId}-name-error`} className={styles.error} role="alert">
                {errors.name}
              </p>
            ) : null}
          </div>

          <div className={styles.field}>
            <label htmlFor={`${fieldId}-base-url`}>Base URL</label>
            <input
              id={`${fieldId}-base-url`}
              type="url"
              value={baseUrl}
              onChange={(event) => {
                setBaseUrl(event.target.value);
                setErrors((previous) => ({ ...previous, baseUrl: undefined, form: undefined }));
              }}
              placeholder="https://api.exemplo.com/v1"
              autoComplete="off"
              spellCheck={false}
              aria-invalid={errors.baseUrl ? 'true' : undefined}
              aria-describedby={
                errors.baseUrl ? `${fieldId}-base-url-error` : `${fieldId}-base-url-help`
              }
              className={errors.baseUrl ? styles.inputError : undefined}
            />
            {errors.baseUrl ? (
              <p id={`${fieldId}-base-url-error`} className={styles.error} role="alert">
                {errors.baseUrl}
              </p>
            ) : (
              <p id={`${fieldId}-base-url-help`} className={styles.help}>
                Endereço usado pelo Core para chamar o provedor.
              </p>
            )}
          </div>

          <div className={styles.field}>
            <label htmlFor={`${fieldId}-credential`}>Credencial (opcional)</label>
            <input
              id={`${fieldId}-credential`}
              type="password"
              value={credential}
              onChange={(event) => {
                setCredential(event.target.value);
                setErrors((previous) => ({ ...previous, credential: undefined, form: undefined }));
              }}
              placeholder={
                isEdit
                  ? 'Deixe em branco para manter a credencial atual'
                  : 'Cole a chave do provedor, se houver'
              }
              autoComplete="new-password"
              spellCheck={false}
              aria-invalid={errors.credential ? 'true' : undefined}
              aria-describedby={
                errors.credential ? `${fieldId}-credential-error` : `${fieldId}-credential-help`
              }
              className={errors.credential ? styles.inputError : undefined}
            />
            {errors.credential ? (
              <p id={`${fieldId}-credential-error`} className={styles.error} role="alert">
                {errors.credential}
              </p>
            ) : (
              <p id={`${fieldId}-credential-help`} className={styles.help}>
                {hasCredential
                  ? 'Existe uma credencial guardada. Digite um novo valor para substituí-la.'
                  : 'A credencial é guardada com a proteção do Windows e não é exibida depois de salva.'}
              </p>
            )}
            {isEdit && hasCredential ? (
              <button
                type="button"
                className={styles.clearButton}
                onClick={() => void handleClearCredential()}
                disabled={locked}
              >
                {clearing ? 'Removendo credencial…' : 'Remover credencial guardada'}
              </button>
            ) : null}
          </div>
        </div>

        <div className={styles.aliases}>
          <div className={styles.aliasesHead}>
            <div>
              <span className={styles.aliasesTitle}>Aliases de modelo (opcional)</span>
              <p className={styles.help}>
                Aliases permitem pedir por um nome simples e o Core traduzir para o nome real do
                provedor.
              </p>
            </div>
            <button
              type="button"
              className={styles.addAliasButton}
              onClick={() => setAliases((previous) => [...previous, { alias: '', model: '' }])}
              disabled={locked}
            >
              <Plus size={13} strokeWidth={2.2} aria-hidden="true" />
              Alias
            </button>
          </div>
          {aliases.length > 0 ? (
            <div className={styles.aliasList}>
              {aliases.map((row, index) => (
                <div key={index} className={styles.aliasRow}>
                  <input
                    type="text"
                    className={styles.aliasInput}
                    value={row.alias}
                    placeholder="gpt-4"
                    aria-label={`Alias ${index + 1}`}
                    autoComplete="off"
                    spellCheck={false}
                    onChange={(event) => {
                      const value = event.target.value;
                      setAliases((previous) =>
                        previous.map((item, i) => (i === index ? { ...item, alias: value } : item)),
                      );
                      setErrors((previous) => ({ ...previous, aliases: undefined, form: undefined }));
                    }}
                  />
                  <ArrowRight size={14} strokeWidth={2} className={styles.aliasArrow} aria-hidden="true" />
                  <input
                    type="text"
                    className={styles.aliasInput}
                    value={row.model}
                    placeholder="seu-modelo-real"
                    aria-label={`Modelo real do alias ${index + 1}`}
                    autoComplete="off"
                    spellCheck={false}
                    onChange={(event) => {
                      const value = event.target.value;
                      setAliases((previous) =>
                        previous.map((item, i) => (i === index ? { ...item, model: value } : item)),
                      );
                      setErrors((previous) => ({ ...previous, aliases: undefined, form: undefined }));
                    }}
                  />
                  <button
                    type="button"
                    className={styles.removeAliasButton}
                    aria-label={`Remover alias ${index + 1}`}
                    title="Remover alias"
                    disabled={locked}
                    onClick={() => setAliases((previous) => previous.filter((_, i) => i !== index))}
                  >
                    <Trash2 size={14} strokeWidth={2} aria-hidden="true" />
                  </button>
                </div>
              ))}
            </div>
          ) : null}
          {errors.aliases ? (
            <p className={styles.error} role="alert">
              {errors.aliases}
            </p>
          ) : (
            <p className={styles.help}>Ex.: gpt-4 → seu-modelo-real</p>
          )}
        </div>

        <div className={styles.options}>
          <label className={styles.checkRow}>
            <input
              type="checkbox"
              checked={enabled}
              onChange={(event) => setEnabled(event.target.checked)}
            />
            <span>
              <strong>Habilitado</strong>
              <small>Participa da cadeia do Core.</small>
            </span>
          </label>
        </div>

        {errors.form ? (
          <p className={styles.error} role="alert">
            {errors.form}
          </p>
        ) : null}

        <div className={styles.footer}>
          <button
            type="button"
            className={styles.secondaryButton}
            onClick={onClose}
            disabled={locked}
          >
            Cancelar
          </button>
          <button type="submit" className={styles.primaryButton} disabled={locked}>
            {saving ? (
              <Loader2 size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
            ) : null}
            {saving ? 'Salvando…' : isEdit ? 'Salvar alterações' : 'Adicionar provedor'}
          </button>
        </div>
      </form>
    </Modal>
  );
}
