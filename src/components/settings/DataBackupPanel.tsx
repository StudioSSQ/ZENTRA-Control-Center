import { useCallback, useEffect, useState } from 'react';
import {
  Archive,
  CircleAlert,
  CircleCheck,
  Copy,
  Database,
  FolderOpen,
  LoaderCircle,
  Lock,
  RefreshCw,
  RotateCcw,
  Search,
  ShieldCheck,
  X,
} from 'lucide-react';
import {
  copyText,
  createBackup,
  inspectBackup,
  listBackups,
  openDataFolder,
  restoreBackup,
} from '../../lib/prototypeBridge';
import type {
  BackupInspection,
  BackupListItem,
  BackupResult,
  RestoreResult,
} from '../../types';
import { useSettings } from './SettingsContext';
import {
  Button,
  Card,
  formatBytes,
  formatDateTime,
  formatIso,
  HelpTip,
  Notice,
  PanelHead,
  StatusPill,
} from './SettingsUi';
import styles from './Settings.module.css';

type Message = { tone: 'ok' | 'error' | 'info'; text: string } | null;

interface CategoryMeta {
  id: string;
  pt: string;
  en: string;
  descPt: string;
  descEn: string;
  emptyPt?: string;
  emptyEn?: string;
}

const BACKUP_CATEGORIES: CategoryMeta[] = [
  {
    id: 'preferences',
    pt: 'Preferências',
    en: 'Preferences',
    descPt: 'Configurações gerais: idioma, dicas, comportamento e diagnóstico.',
    descEn: 'General settings: language, hints, behavior and diagnostics.',
  },
  {
    id: 'visualProfiles',
    pt: 'Perfis visuais',
    en: 'Visual profiles',
    descPt: 'Tema e cor de destaque (appearance.json).',
    descEn: 'Theme and accent color (appearance.json).',
  },
  {
    id: 'providers',
    pt: 'Provedores',
    en: 'Providers',
    descPt: 'Configuração de provedores de IA.',
    descEn: 'AI provider configuration.',
    emptyPt: 'Configuração dos provedores (protegida por DPAPI).',
    emptyEn: 'Provider configuration (protected by DPAPI).',
  },
  {
    id: 'routingChains',
    pt: 'Cadeias de roteamento',
    en: 'Routing chains',
    descPt: 'Cadeias de modelos e alternativas.',
    descEn: 'Model chains and fallbacks.',
    emptyPt: 'Derivada dos provedores habilitados, por ordem.',
    emptyEn: 'Derived from enabled providers, by order.',
  },
  {
    id: 'connectedApps',
    pt: 'Aplicativos conectados',
    en: 'Connected apps',
    descPt: 'Arquivos de aplicativos adicionados por você em ...\\manifests.',
    descEn: 'App files added by you in ...\\manifests.',
  },
  {
    id: 'sessionHistory',
    pt: 'Histórico de sessões',
    en: 'Session history',
    descPt: 'Sessões locais do ZENTRA.',
    descEn: 'Local ZENTRA sessions.',
    emptyPt: 'Ainda não produzido nesta versão.',
    emptyEn: 'Not yet produced in this version.',
  },
  {
    id: 'logs',
    pt: 'Logs e diagnósticos',
    en: 'Logs and diagnostics',
    descPt: 'Registro estruturado de eventos (quando ativado).',
    descEn: 'Structured event log (when enabled).',
  },
];

const DEFAULT_SELECTED = ['preferences', 'visualProfiles', 'connectedApps', 'logs'];

const STORAGE_LABELS: Record<string, { pt: string; en: string; notePt?: string; noteEn?: string }> = {
  preferences: { pt: 'Preferências gerais', en: 'General preferences' },
  visualProfile: { pt: 'Perfil visual', en: 'Visual profile' },
  providers: {
    pt: 'Provedores',
    en: 'Providers',
    notePt: 'Configuração dos provedores (protegida por DPAPI).',
    noteEn: 'Provider configuration (protected by DPAPI).',
  },
  routing: {
    pt: 'Cadeias de roteamento',
    en: 'Routing chains',
    notePt: 'Derivada dos provedores habilitados, por ordem.',
    noteEn: 'Derived from enabled providers, by order.',
  },
  sessions: {
    pt: 'Histórico de sessões',
    en: 'Session history',
    notePt: 'ainda não produzido nesta versão',
    noteEn: 'not yet produced in this version',
  },
  manifests: { pt: 'Arquivos de aplicativos conectados', en: 'Connected app files' },
  logs: { pt: 'Logs e diagnósticos', en: 'Logs and diagnostics' },
  backups: { pt: 'Backups', en: 'Backups' },
  exports: { pt: 'Relatórios exportados', en: 'Exported reports' },
};

function toggleId(set: Set<string>, id: string): Set<string> {
  const next = new Set(set);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  return next;
}

function categoryLabel(meta: CategoryMeta | undefined, id: string, lang: 'pt-BR' | 'en', fallback: string): string {
  if (meta) return lang === 'en' ? meta.en : meta.pt;
  return fallback || id;
}

export function DataBackupPanel() {
  const { bundle, tr, lang, reload, nativeAvailable } = useSettings();
  const storage = bundle.storage;
  const [backups, setBackups] = useState<BackupListItem[]>([]);
  const [selectedCats, setSelectedCats] = useState<Set<string>>(() => new Set(DEFAULT_SELECTED));
  const [label, setLabel] = useState('');
  const [creating, setCreating] = useState(false);
  const [backupResult, setBackupResult] = useState<BackupResult | null>(null);
  const [message, setMessage] = useState<Message>(null);
  const [openingFolder, setOpeningFolder] = useState(false);
  const [inspectingFile, setInspectingFile] = useState<string | null>(null);
  const [inspection, setInspection] = useState<BackupInspection | null>(null);
  const [restoreSelection, setRestoreSelection] = useState<Set<string>>(new Set());
  const [confirmingRestore, setConfirmingRestore] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [restoreResult, setRestoreResult] = useState<RestoreResult | null>(null);

  const loadList = useCallback(async () => {
    const result = await listBackups();
    if (result.ok) setBackups(result.data);
  }, []);

  useEffect(() => {
    void loadList();
  }, [loadList]);

  const metaFor = (id: string) => BACKUP_CATEGORIES.find((c) => c.id === id);

  const handleCopyPath = async () => {
    const ok = await copyText(storage.root);
    setMessage({
      tone: ok ? 'ok' : 'error',
      text: ok
        ? tr('Caminho copiado para a área de transferência.', 'Path copied to the clipboard.')
        : tr('Não foi possível copiar o caminho.', 'Could not copy the path.'),
    });
  };

  const handleOpenFolder = async (kind: 'data' | 'backups') => {
    setOpeningFolder(true);
    setMessage(null);
    const result = await openDataFolder(kind);
    setOpeningFolder(false);
    if (result.ok) {
      setMessage({
        tone: 'ok',
        text: tr(`Pasta aberta no Explorador de Arquivos: ${result.data}`, `Folder opened in File Explorer: ${result.data}`),
      });
      await reload();
    } else {
      setMessage({ tone: 'error', text: result.error });
    }
  };

  const handleCreate = async () => {
    setMessage(null);
    setBackupResult(null);
    if (selectedCats.size === 0) {
      setMessage({
        tone: 'error',
        text: tr('Selecione ao menos uma categoria para o backup.', 'Select at least one category for the backup.'),
      });
      return;
    }
    setCreating(true);
    const result = await createBackup(label.trim() || null, Array.from(selectedCats));
    setCreating(false);
    if (!result.ok) {
      setMessage({ tone: 'error', text: result.error });
      return;
    }
    setBackupResult(result.data);
    setMessage({
      tone: 'ok',
      text: tr(`Backup criado: ${result.data.fileName}`, `Backup created: ${result.data.fileName}`),
    });
    setLabel('');
    await loadList();
    await reload();
  };

  const handleInspect = async (fileName: string) => {
    setMessage(null);
    setRestoreResult(null);
    setConfirmingRestore(false);
    setInspectingFile(fileName);
    const result = await inspectBackup(fileName);
    setInspectingFile(null);
    if (!result.ok) {
      setInspection(null);
      setMessage({ tone: 'error', text: result.error });
      return;
    }
    setInspection(result.data);
    setRestoreSelection(
      new Set(result.data.categories.filter((c) => c.itemCount > 0).map((c) => c.id)),
    );
  };

  const handleRestore = async () => {
    if (!inspection) return;
    setMessage(null);
    setRestoreResult(null);
    if (restoreSelection.size === 0) {
      setMessage({
        tone: 'error',
        text: tr('Selecione ao menos uma categoria para restaurar.', 'Select at least one category to restore.'),
      });
      return;
    }
    setRestoring(true);
    const result = await restoreBackup(inspection.fileName, Array.from(restoreSelection));
    setRestoring(false);
    setConfirmingRestore(false);
    if (!result.ok) {
      setMessage({ tone: 'error', text: result.error });
      return;
    }
    setRestoreResult(result.data);
    setMessage({
      tone: 'ok',
      text: tr(
        `Backup restaurado. Backup de segurança do estado anterior: ${result.data.safetyBackup}`,
        `Backup restored. Safety backup of the previous state: ${result.data.safetyBackup}`,
      ),
    });
    await loadList();
    await reload();
    const re = await inspectBackup(inspection.fileName);
    if (re.ok) {
      setInspection(re.data);
      setRestoreSelection(new Set(re.data.categories.filter((c) => c.itemCount > 0).map((c) => c.id)));
    }
  };

  const accessTone =
    storage.accessState === 'writable'
      ? 'ok'
      : storage.accessState === 'missing'
        ? 'warn'
        : storage.accessState === 'unavailable'
          ? 'muted'
          : 'error';
  const accessLabel =
    storage.accessState === 'writable'
      ? tr('Leitura e escrita', 'Read and write')
      : storage.accessState === 'missing'
        ? tr('Pasta ainda não criada', 'Folder not created yet')
        : storage.accessState === 'unavailable'
          ? tr('Indisponível na prévia web', 'Unavailable in web preview')
          : tr('Sem permissão de escrita', 'No write permission');

  const messageTone = message?.tone === 'ok' ? 'ok' : message?.tone === 'error' ? 'error' : 'info';

  return (
    <>
      <PanelHead
        title={tr('Dados e backups', 'Data and backups')}
        description={tr(
          'Localização real dos dados de execução, backup seletivo no formato .zentra-backup e restauração com pré-visualização e backup de segurança.',
          'Real location of runtime data, selective backup in .zentra-backup format and restore with preview and safety backup.',
        )}
      />

      {message ? (
        <Notice
          tone={messageTone}
          icon={
            message.tone === 'ok' ? (
              <CircleCheck size={16} strokeWidth={2} aria-hidden="true" />
            ) : message.tone === 'error' ? (
              <CircleAlert size={16} strokeWidth={2} aria-hidden="true" />
            ) : (
              <Database size={16} strokeWidth={2} aria-hidden="true" />
            )
          }
        >
          {message.text}
        </Notice>
      ) : null}

      <Card
        title={tr('Localização dos dados', 'Data location')}
        description={tr(
          'Dados de execução ficam separados dos arquivos de desenvolvimento.',
          'Runtime data is kept separate from development materials.',
        )}
        aside={
          <StatusPill tone={accessTone}>{accessLabel}</StatusPill>
        }
      >
        <div className={styles.pathRow}>
          <div className={styles.pathBox}>
            <span className={styles.pathLabel}>{tr('Caminho atual', 'Current path')}</span>
            <code className={styles.pathValue}>{storage.root}</code>
          </div>
          <div className={styles.pathActions}>
            <Button
              icon={<Copy size={14} strokeWidth={2} aria-hidden="true" />}
              onClick={() => void handleCopyPath()}
            >
              {tr('Copiar caminho', 'Copy path')}
            </Button>
            <Button
              variant="primary"
              icon={
                openingFolder ? (
                  <LoaderCircle size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                ) : (
                  <FolderOpen size={14} strokeWidth={2} aria-hidden="true" />
                )
              }
              disabled={!nativeAvailable || openingFolder}
              onClick={() => void handleOpenFolder('data')}
            >
              {tr('Abrir pasta', 'Open folder')}
            </Button>
          </div>
        </div>
        <p className={styles.accessDetail}>{storage.accessDetail}</p>

        <dl className={styles.factGrid}>
          <div>
            <dt>{tr('Espaço ocupado', 'Used space')}</dt>
            <dd>{formatBytes(storage.totalBytes)}</dd>
          </div>
          <div>
            <dt>{tr('Backups existentes', 'Existing backups')}</dt>
            <dd>{storage.backupCount}</dd>
          </div>
          <div>
            <dt>{tr('Pasta de backups', 'Backups folder')}</dt>
            <dd className={styles.mono}>{storage.backupsDir || '—'}</dd>
          </div>
          <div>
            <dt>{tr('Logs de diagnóstico', 'Diagnostic logs')}</dt>
            <dd>
              {storage.logEnabled ? tr('Ativado', 'Enabled') : tr('Desativado por padrão', 'Off by default')} •{' '}
              {formatBytes(storage.logFileBytes)}
            </dd>
          </div>
        </dl>

        <div className={styles.subSection}>
          <h4>
            {tr('Tipos de dados armazenados', 'Stored data types')}
            <HelpTip
              text={tr(
                'A lista vem de medições reais das pastas e arquivos. Itens “ainda não usados” mostram onde os dados ficarão quando o Core os produzir.',
                'The list comes from real folder and file measurements. “Not yet used” items show where data will live once the Core produces it.',
              )}
            />
          </h4>
          <ul className={styles.storageList}>
            {storage.entries.map((entry) => {
              const meta = STORAGE_LABELS[entry.key];
              const name = meta ? (lang === 'en' ? meta.en : meta.pt) : entry.key;
              const note = meta ? (lang === 'en' ? meta.noteEn : meta.notePt) : undefined;
              return (
                <li key={entry.key}>
                  <span className={styles.storageName}>
                    {name}
                    {note ? <em> — {note}</em> : null}
                  </span>
                  <code className={styles.storagePath}>{entry.relativePath}</code>
                  <span className={styles.storageSize}>
                    {entry.exists ? formatBytes(entry.bytes) : tr('ausente', 'absent')}
                  </span>
                </li>
              );
            })}
            {storage.entries.length === 0 ? (
              <li className={styles.storageEmpty}>
                {tr('Prévia web: sem pasta de dados nativa.', 'Web preview: no native data folder.')}
              </li>
            ) : null}
          </ul>
        </div>
      </Card>

      <Card
        title={tr('Backup seletivo', 'Selective backup')}
        description={tr(
          'Escolha individualmente as categorias. O pacote inclui a lista dos arquivos, versão de origem, categorias, verificação de integridade e os dados selecionados.',
          'Choose each category. The package includes the file list, source version, categories, an integrity check and the selected data.',
        )}
      >
        <div className={styles.checkGrid} role="group" aria-label={tr('Categorias do backup', 'Backup categories')}>
          {BACKUP_CATEGORIES.map((cat) => (
            <label key={cat.id} className={`${styles.checkCard} ${selectedCats.has(cat.id) ? styles.checkCardOn : ''}`}>
              <input
                type="checkbox"
                checked={selectedCats.has(cat.id)}
                onChange={() => setSelectedCats((prev) => toggleId(prev, cat.id))}
              />
              <span>
                <strong>{lang === 'en' ? cat.en : cat.pt}</strong>
                <small>{lang === 'en' ? cat.descEn : cat.descPt}</small>
                {cat.emptyPt ? <em>{lang === 'en' ? cat.emptyEn : cat.emptyPt}</em> : null}
              </span>
            </label>
          ))}
          <label className={`${styles.checkCard} ${styles.checkCardDisabled}`}>
            <input type="checkbox" checked={false} disabled readOnly />
            <span>
              <strong>
                <Lock size={12} strokeWidth={2} aria-hidden="true" /> {tr('Credenciais (sempre excluídas)', 'Credentials (always excluded)')}
              </strong>
              <small>
                {tr(
                  'Credenciais ficam protegidas pelo Windows (DPAPI) e nunca entram no backup.',
                  'Credentials are protected by Windows (DPAPI) and never enter the backup.',
                )}
              </small>
            </span>
          </label>
        </div>

        <div className={styles.inlineForm}>
          <label className={styles.fieldGrow}>
            <span>{tr('Rótulo opcional', 'Optional label')}</span>
            <input
              type="text"
              className={styles.textInput}
              value={label}
              maxLength={40}
              placeholder={tr('Ex.: antes de atualizar', 'E.g. before updating')}
              onChange={(event) => setLabel(event.target.value)}
            />
          </label>
          <Button
            variant="primary"
            icon={
              creating ? (
                <LoaderCircle size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
              ) : (
                <Archive size={14} strokeWidth={2} aria-hidden="true" />
              )
            }
            disabled={creating || !nativeAvailable}
            onClick={() => void handleCreate()}
          >
            {creating ? tr('Criando backup…', 'Creating backup…') : tr('Criar backup', 'Create backup')}
          </Button>
        </div>

        {backupResult ? (
          <div className={styles.resultBox}>
            <div className={styles.resultHead}>
              <ShieldCheck size={16} strokeWidth={2} aria-hidden="true" />
              <strong>{tr('Backup criado e gravado localmente', 'Backup created and saved locally')}</strong>
            </div>
            <dl className={styles.factGrid}>
              <div>
                <dt>{tr('Arquivo', 'File')}</dt>
                <dd className={styles.mono}>{backupResult.fileName}</dd>
              </div>
              <div>
                <dt>{tr('Tamanho', 'Size')}</dt>
                <dd>{formatBytes(backupResult.sizeBytes)}</dd>
              </div>
              <div className={styles.factWide}>
                <dt>{tr('Localização', 'Location')}</dt>
                <dd className={styles.mono}>{backupResult.path}</dd>
              </div>
              <div className={styles.factWide}>
                <dt>{tr('Integridade SHA-256', 'SHA-256 integrity')}</dt>
                <dd className={styles.mono}>{backupResult.digest}</dd>
              </div>
            </dl>
            <ul className={styles.countList}>
              {backupResult.categories.map((cat) => {
                const meta = metaFor(cat.id);
                return (
                  <li key={cat.id}>
                    {categoryLabel(meta, cat.id, lang, cat.label)}:{' '}
                    <strong>
                      {cat.itemCount} {cat.itemCount === 1 ? tr('item', 'item') : tr('itens', 'items')}
                    </strong>{' '}
                    ({formatBytes(cat.bytes)})
                  </li>
                );
              })}
            </ul>
            <p className={styles.inlineNote}>
              {tr(
                'Categorias sem dados foram registradas com 0 itens. Credenciais não foram incluídas.',
                'Categories without data were recorded with 0 items. Credentials were not included.',
              )}
            </p>
          </div>
        ) : null}
      </Card>

      <Card
        title={tr('Backups existentes', 'Existing backups')}
        description={tr(
          'Inspecione antes de restaurar. A restauração nunca acontece sem confirmação e sempre cria antes um backup do estado atual.',
          'Inspect before restoring. Restore never happens without confirmation and always creates a backup of the current state first.',
        )}
        aside={
          <Button
            variant="ghost"
            icon={<RefreshCw size={14} strokeWidth={2} aria-hidden="true" />}
            onClick={() => {
              void loadList();
              void reload();
            }}
          >
            {tr('Atualizar lista', 'Refresh list')}
          </Button>
        }
      >
        <div className={styles.backupFolderRow}>
          <span className={styles.mono}>{storage.backupsDir || '—'}</span>
          <Button
            icon={<FolderOpen size={14} strokeWidth={2} aria-hidden="true" />}
            disabled={!nativeAvailable || openingFolder}
            onClick={() => void handleOpenFolder('backups')}
          >
            {tr('Abrir pasta de backups', 'Open backups folder')}
          </Button>
        </div>

        {backups.length === 0 ? (
          <p className={styles.emptyText}>
            {nativeAvailable
              ? tr(
                  'Nenhum backup encontrado nesta pasta. Crie o primeiro backup seletivo acima.',
                  'No backup found in this folder. Create the first selective backup above.',
                )
              : tr('Prévia web: a lista de backups só funciona no aplicativo nativo.', 'Web preview: the backup list only works in the native app.')}
          </p>
        ) : (
          <ul className={styles.backupList}>
            {backups.map((item) => {
              const active = inspection?.fileName === item.fileName;
              return (
                <li key={item.fileName} className={active ? styles.backupItemActive : undefined}>
                  <div className={styles.backupInfo}>
                    <Archive size={15} strokeWidth={1.9} aria-hidden="true" />
                    <div>
                      <strong className={styles.mono}>{item.fileName}</strong>
                      <span>
                        {formatBytes(item.sizeBytes)} • {formatDateTime(item.modifiedAtMs, lang)}
                      </span>
                    </div>
                  </div>
                  <Button
                    icon={
                      inspectingFile === item.fileName ? (
                        <LoaderCircle size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                      ) : (
                        <Search size={14} strokeWidth={2} aria-hidden="true" />
                      )
                    }
                    disabled={inspectingFile !== null}
                    onClick={() => void handleInspect(item.fileName)}
                  >
                    {inspectingFile === item.fileName
                      ? tr('Inspecionando…', 'Inspecting…')
                      : tr('Inspecionar', 'Inspect')}
                  </Button>
                </li>
              );
            })}
          </ul>
        )}

        {inspection ? (
          <div className={styles.inspection}>
            <div className={styles.inspectionHead}>
              <div>
                <span className={styles.eyebrow}>{tr('Pré-visualização do backup', 'Backup preview')}</span>
                <h4 className={styles.mono}>{inspection.fileName}</h4>
              </div>
              <div className={styles.inspectionBadges}>
                <StatusPill tone={inspection.integrityOk ? 'ok' : 'error'}>
                  {inspection.integrityOk
                    ? tr('Integridade verificada', 'Integrity verified')
                    : tr('Integridade inválida', 'Invalid integrity')}
                </StatusPill>
                <Button
                  variant="ghost"
                  icon={<X size={14} strokeWidth={2} aria-hidden="true" />}
                  onClick={() => {
                    setInspection(null);
                    setConfirmingRestore(false);
                    setRestoreResult(null);
                  }}
                >
                  {tr('Fechar inspeção', 'Close inspection')}
                </Button>
              </div>
            </div>

            {inspection.error ? (
              <Notice tone="error" icon={<CircleAlert size={16} strokeWidth={2} aria-hidden="true" />}>
                {inspection.error}
              </Notice>
            ) : null}
            {inspection.warnings.map((warning) => (
              <Notice key={warning} tone="warn" icon={<CircleAlert size={16} strokeWidth={2} aria-hidden="true" />}>
                {warning}
              </Notice>
            ))}

            <dl className={styles.factGrid}>
              <div>
                <dt>{tr('Formato', 'Format')}</dt>
                <dd>
                  {inspection.format} v{inspection.formatVersion}
                </dd>
              </div>
              <div>
                <dt>{tr('Criado em', 'Created at')}</dt>
                <dd>{formatIso(inspection.createdAt, lang)}</dd>
              </div>
              <div>
                <dt>{tr('Versão de origem', 'Source version')}</dt>
                <dd>{inspection.appVersion}</dd>
              </div>
              <div>
                <dt>{tr('Criptografado', 'Encrypted')}</dt>
                <dd>{inspection.encrypted ? tr('Sim', 'Yes') : tr('Não', 'No')}</dd>
              </div>
              <div>
                <dt>{tr('Proteção', 'Protection')}</dt>
                <dd>
                  {inspection.encrypted
                    ? `DPAPI (${inspection.encryptionMethod})`
                    : tr('Nenhuma (v1)', 'None (v1)')}
                </dd>
              </div>
              <div className={styles.factWide}>
                <dt>{tr('Resumo SHA-256 registrado', 'Stored SHA-256 digest')}</dt>
                <dd className={styles.mono}>{inspection.storedDigest}</dd>
              </div>
              <div className={styles.factWide}>
                <dt>{tr('Resumo calculado agora', 'Digest computed now')}</dt>
                <dd className={styles.mono}>{inspection.computedDigest}</dd>
              </div>
            </dl>

            {inspection.encrypted ? (
              <Notice tone="info" icon={<ShieldCheck size={16} strokeWidth={2} aria-hidden="true" />}>
                {tr(
                  'Backup protegido por DPAPI para esta conta Windows. Para transferir a outra máquina ou conta, veja docs/BACKUP_AND_RESTORE.md: a restauração v2 exige a mesma conta Windows que criou o backup.',
                  'Backup protected by DPAPI for this Windows account. To move it to another machine or account, see docs/BACKUP_AND_RESTORE.md: v2 restore requires the same Windows account that created it.',
                )}
              </Notice>
            ) : (
              <Notice tone="warn" icon={<CircleAlert size={16} strokeWidth={2} aria-hidden="true" />}>
                {tr(
                  'Backup antigo (v1) — sem criptografia. Os dados ficam legíveis em Base64 e o metadata pode não ter integridade verificada.',
                  'Old backup (v1) — unencrypted. Data is readable in Base64 and metadata integrity may be unverified.',
                )}
              </Notice>
            )}

            <div className={styles.subSection}>
              <h4>{tr('Categorias no backup', 'Categories in the backup')}</h4>
              <ul className={styles.inspectionCats}>
                {inspection.categories.map((cat) => {
                  const meta = metaFor(cat.id);
                  const disabled = !inspection.valid || cat.itemCount === 0;
                  return (
                    <li key={cat.id} className={restoreSelection.has(cat.id) ? styles.inspectionCatOn : undefined}>
                      <label>
                        <input
                          type="checkbox"
                          checked={restoreSelection.has(cat.id)}
                          disabled={disabled}
                          onChange={() => setRestoreSelection((prev) => toggleId(prev, cat.id))}
                        />
                        <span>
                          <strong>{categoryLabel(meta, cat.id, lang, cat.label)}</strong>
                          <small>
                            {tr('No backup:', 'In backup:')} {cat.itemCount}{' '}
                            {tr('itens', 'items')} • {tr('Atual:', 'Current:')} {cat.currentItemCount}
                            {cat.currentExists ? '' : ` (${tr('ausente', 'absent')})`}
                          </small>
                        </span>
                      </label>
                      {cat.conflict ? (
                        <StatusPill tone="warn">{tr('Conflito: dados atuais diferentes', 'Conflict: current data differs')}</StatusPill>
                      ) : cat.itemCount === 0 ? (
                        <StatusPill tone="muted">{tr('Vazio', 'Empty')}</StatusPill>
                      ) : (
                        <StatusPill tone="ok">{tr('Sem conflito', 'No conflict')}</StatusPill>
                      )}
                    </li>
                  );
                })}
              </ul>
            </div>

            {inspection.valid ? (
              <div className={styles.restoreActions}>
                {!confirmingRestore ? (
                  <Button
                    variant="primary"
                    icon={<RotateCcw size={14} strokeWidth={2} aria-hidden="true" />}
                    disabled={restoreSelection.size === 0 || restoring}
                    onClick={() => setConfirmingRestore(true)}
                  >
                    {tr('Restaurar categorias selecionadas', 'Restore selected categories')}
                  </Button>
                ) : (
                  <div className={styles.confirmBox} role="alertdialog" aria-label={tr('Confirmar restauração', 'Confirm restore')}>
                    <strong>
                      {tr(
                        'Confirmar restauração? Um backup do estado atual será criado antes. Categorias selecionadas serão sobrescritas; arquivos existentes que não estão no backup não serão apagados.',
                        'Confirm restore? A backup of the current state will be created first. Selected categories will be overwritten; existing files not in the backup will not be deleted.',
                      )}
                    </strong>
                    <div className={styles.confirmActions}>
                      <Button
                        variant="ghost"
                        disabled={restoring}
                        onClick={() => setConfirmingRestore(false)}
                      >
                        {tr('Cancelar', 'Cancel')}
                      </Button>
                      <Button
                        variant="danger"
                        icon={
                          restoring ? (
                            <LoaderCircle size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
                          ) : (
                            <RotateCcw size={14} strokeWidth={2} aria-hidden="true" />
                          )
                        }
                        disabled={restoring}
                        onClick={() => void handleRestore()}
                      >
                        {restoring ? tr('Restaurando…', 'Restoring…') : tr('Confirmar restauração', 'Confirm restore')}
                      </Button>
                    </div>
                  </div>
                )}
              </div>
            ) : (
              <p className={styles.inlineNote}>
                {tr(
                  'Restauração bloqueada enquanto a integridade não for válida.',
                  'Restore is blocked while integrity is not valid.',
                )}
              </p>
            )}

            {restoreResult ? (
              <div className={styles.resultBox}>
                <div className={styles.resultHead}>
                  <CircleCheck size={16} strokeWidth={2} aria-hidden="true" />
                  <strong>{tr('Restauração concluída', 'Restore completed')}</strong>
                </div>
                <p>
                  {tr('Arquivos gravados:', 'Files written:')} <strong>{restoreResult.filesWritten}</strong> •{' '}
                  {tr('Backup de segurança:', 'Safety backup:')}{' '}
                  <code className={styles.mono}>{restoreResult.safetyBackup}</code>
                </p>
                <ul className={styles.countList}>
                  {restoreResult.restored.map((cat) => (
                    <li key={cat.id}>
                      {cat.label}: {cat.filesWritten} {tr('arquivo(s) restaurado(s)', 'file(s) restored')}
                    </li>
                  ))}
                </ul>
                {restoreResult.warnings.map((warning) => (
                  <p key={warning} className={styles.inlineNote}>
                    {warning}
                  </p>
                ))}
              </div>
            ) : null}
          </div>
        ) : null}
      </Card>

      <p className={styles.footnote}>
        <ShieldCheck size={14} strokeWidth={1.9} aria-hidden="true" />
        <span>
          {tr(
            'Backups novos (.zentra-backup v2) são protegidos com a conta do Windows deste computador e incluem uma lista de verificação dos dados. Backups antigos continuam restauráveis, com aviso. Restaurar um backup novo exige a mesma conta do Windows.',
            'New backups (.zentra-backup v2) are protected with this computer’s Windows account and include a data checklist. Old backups remain restorable with a warning. Restoring a new backup requires the same Windows account.',
          )}
        </span>
      </p>
    </>
  );
}
