import { useState } from 'react';
import { ArrowRight, CircleAlert, CircleCheck, FileText, FolderOpen, LoaderCircle, Monitor, Power, X } from 'lucide-react';
import { openDataFolder, pickDataFolder, setDataFolder, setUiStartup, setOnboardingCompleted } from '../../lib/prototypeBridge';
import { useSettings } from './SettingsContext';
import {
  Button,
  Card,
  HelpTip,
  Notice,
  PanelHead,
  SettingRow,
  StatusPill,
  Toggle,
} from './SettingsUi';
import styles from './Settings.module.css';

export function GeneralPanel() {
  const { bundle, tr, updateGeneral, saving, reload, setCategory, nativeAvailable, createDesktopShortcut } = useSettings();
  const { general, startup } = bundle;
  const [startupBusy, setStartupBusy] = useState(false);
  const [startupMessage, setStartupMessage] = useState<{ tone: 'ok' | 'error'; text: string } | null>(null);
  const [folderBusy, setFolderBusy] = useState(false);
  const [folderMessage, setFolderMessage] = useState<{ tone: 'ok' | 'error'; text: string } | null>(null);
  const [shortcutMessage, setShortcutMessage] = useState<{ tone: 'ok' | 'error'; text: string } | null>(null);
  const [shortcutBusy, setShortcutBusy] = useState(false);
  const [revisitBusy, setRevisitBusy] = useState(false);
  const [revisitMessage, setRevisitMessage] = useState<{ tone: 'ok' | 'error'; text: string } | null>(null);

  const toggleUiStartup = async (next: boolean) => {
    setStartupMessage(null);
    setStartupBusy(true);
    const result = await setUiStartup(next);
    setStartupBusy(false);
    if (result.ok) {
      await reload();
      setStartupMessage({ tone: 'ok', text: result.data.detail });
    } else {
      setStartupMessage({ tone: 'error', text: result.error });
    }
  };

  const changeDataFolder = async () => {
    if (folderBusy) return;
    setFolderMessage(null);
    setFolderBusy(true);
    const picked = await pickDataFolder(bundle.storage.root);
    if (!picked.ok) {
      setFolderBusy(false);
      setFolderMessage({ tone: 'error', text: picked.error });
      return;
    }
    if (!picked.data) {
      setFolderBusy(false);
      return;
    }
    if (picked.data === bundle.storage.root) {
      setFolderBusy(false);
      setFolderMessage({
        tone: 'ok',
        text: tr('A pasta escolhida já é a pasta de dados atual.', 'The chosen folder is already the current data folder.'),
      });
      return;
    }
    const result = await setDataFolder(picked.data);
    setFolderBusy(false);
    if (result.ok) {
      await reload();
      setFolderMessage({
        tone: 'ok',
        text: tr(
          `Pasta de dados alterada para ${result.data.storage.root}. Preferências atuais foram levadas; backups e logs antigos permanecem na pasta anterior.`,
          `Data folder changed to ${result.data.storage.root}. Current preferences were carried over; old backups and logs remain in the previous folder.`,
        ),
      });
    } else {
      setFolderMessage({ tone: 'error', text: result.error });
    }
  };

  const openFolder = async () => {
    const result = await openDataFolder('data');
    if (!result.ok) {
      setFolderMessage({ tone: 'error', text: result.error });
    }
  };

  const handleCreateShortcut = async () => {
    setShortcutMessage(null);
    setShortcutBusy(true);
    const ok = await createDesktopShortcut();
    setShortcutBusy(false);
    if (ok) {
      setShortcutMessage({ tone: 'ok', text: tr('Atalho criado na área de trabalho.', 'Shortcut created on the desktop.') });
    } else {
      setShortcutMessage({ tone: 'error', text: tr('Não foi possível criar o atalho na área de trabalho.', 'Could not create the shortcut on the desktop.') });
    }
  };

  const handleToggleIntro = async (next: boolean) => {
    setRevisitMessage(null);
    setRevisitBusy(true);
    const result = await setOnboardingCompleted(!next);
    setRevisitBusy(false);
    if (result.ok) {
      await reload();
      setRevisitMessage({
        tone: 'ok',
        text: next
          ? tr(
              'O aplicativo mostrará a introdução na próxima abertura. Seus dados e configurações serão preservados.',
              'The app will show the introduction on the next opening. Your data and settings will be preserved.',
            )
          : tr(
              'Introdução desativada. O aplicativo abrirá direto no painel.',
              'Introduction disabled. The app will open straight to the dashboard.',
            ),
      });
    } else {
      setRevisitMessage({ tone: 'error', text: result.error });
    }
  };

  return (
    <>
      <PanelHead
        title={tr('Configurações gerais', 'General settings')}
        description={tr(
          'Idioma, dicas de interface, comportamento ao fechar e inicialização com o Windows. Cada alteração é gravada em settings.json.',
          'Language, interface hints, close behavior and Windows startup. Each change is saved to settings.json.',
        )}
      />

      {!nativeAvailable ? (
        <Notice tone="warn" icon={<CircleAlert size={16} strokeWidth={2} aria-hidden="true" />}>
          {tr(
            'Prévia web: as alterações não podem ser gravadas. Use o aplicativo instalado no computador para salvar as configurações.',
            'Web preview: changes cannot be saved. Use the installed app to save settings.',
          )}
        </Notice>
      ) : null}

      <Card
        title={tr('Idioma', 'Language')}
        description={tr(
          'Afeta a área de Configurações e a navegação principal nesta etapa.',
          'Applies to the Settings area and main navigation in this stage.',
        )}
      >
        <SettingRow
          title={tr('Idioma da interface', 'Interface language')}
          description={tr(
            'English está em tradução parcial: algumas áreas da interface continuam em português nesta etapa.',
            'English is partially translated: some areas of the interface remain in Portuguese in this stage.',
          )}
          help={tr(
            'O idioma fica gravado em settings.json e é aplicado imediatamente. Português (Brasil) é o padrão.',
            'The language is saved to settings.json and applied immediately. Portuguese (Brazil) is the default.',
          )}
        >
          <select
            className={styles.select}
            aria-label={tr('Idioma da interface', 'Interface language')}
            value={general.language === 'en' ? 'en' : 'pt-BR'}
            disabled={saving}
            onChange={(event) => void updateGeneral({ language: event.target.value })}
          >
            <option value="pt-BR">Português (Brasil)</option>
            <option value="en">English</option>
          </select>
        </SettingRow>
      </Card>

      <Card
        title={tr('Pasta de dados', 'Data folder')}
        description={tr(
          'Onde ficam settings.json, perfil visual, backups e diagnósticos. Ao alterar, as preferências atuais são levadas para a nova pasta; backups e logs antigos permanecem onde estão.',
          'Where settings.json, visual profile, backups and diagnostics are stored. When changed, current preferences are carried over to the new folder; old backups and logs remain where they are.',
        )}
        aside={
          <StatusPill tone={bundle.storage.accessState === 'writable' ? 'ok' : 'warn'}>
            {bundle.storage.accessState === 'writable'
              ? tr('gravável', 'writable')
              : bundle.storage.accessState === 'readonly'
                ? tr('somente leitura', 'read-only')
                : tr('ainda não criada', 'not created yet')}
          </StatusPill>
        }
      >
        <SettingRow
          title={tr('Pasta atual', 'Current folder')}
          description={bundle.storage.root}
          help={tr(
            'A localização da pasta de dados fica guardada à parte. A variável ZENTRA_DATA_DIR, quando definida, tem prioridade e bloqueia a troca pela interface.',
            'The data folder location is stored separately. The ZENTRA_DATA_DIR variable, when set, takes priority and blocks changing it from the interface.',
          )}
        >
          <Button
            icon={<FolderOpen size={14} strokeWidth={2} aria-hidden="true" />}
            disabled={!nativeAvailable || folderBusy}
            onClick={() => void changeDataFolder()}
          >
            {folderBusy ? tr('Abrindo seletor…', 'Opening picker…') : tr('Alterar pasta…', 'Change folder…')}
          </Button>
          <Button
            icon={<FolderOpen size={14} strokeWidth={2} aria-hidden="true" />}
            disabled={!nativeAvailable}
            onClick={() => void openFolder()}
          >
            {tr('Abrir pasta', 'Open folder')}
          </Button>
        </SettingRow>
        {folderMessage ? (
          <Notice
            tone={folderMessage.tone === 'ok' ? 'ok' : 'error'}
            icon={
              folderMessage.tone === 'ok' ? (
                <CircleCheck size={15} strokeWidth={2} aria-hidden="true" />
              ) : (
                <CircleAlert size={15} strokeWidth={2} aria-hidden="true" />
              )
            }
          >
            {folderMessage.text}
          </Notice>
        ) : null}
      </Card>

      <Card
        title={tr('Dicas de interface', 'Interface hints')}
        description={tr(
          'Explicações curtas para localizar cada recurso sem procurar em várias categorias.',
          'Short explanations that help locate each feature without searching several categories.',
        )}
      >
        <SettingRow
          title={tr('Mostrar dicas ao passar o mouse', 'Show hints on mouse hover')}
          description={tr(
            'Quando ligado, os ícones de ajuda exibem uma explicação ao passar o mouse. Ligado por padrão.',
            'When on, help icons show an explanation on mouse hover. On by default.',
          )}
          help={tr(
            'As dicas também definem o texto de acessibilidade dos ícones de ajuda.',
            'Hints also set the accessibility text of help icons.',
          )}
        >
          <Toggle
            checked={general.showTooltips}
            onChange={(next) => void updateGeneral({ showTooltips: next })}
            disabled={saving}
            label={tr('Mostrar dicas ao passar o mouse', 'Show hints on mouse hover')}
          />
        </SettingRow>
      </Card>

      <Card
        title={tr('Comportamento ao fechar', 'Close behavior')}
        description={tr(
          'Apenas o comportamento realmente disponível pode ser escolhido.',
          'Only the behavior that is actually available can be selected.',
        )}
      >
        <div className={styles.choiceList} role="group" aria-label={tr('Comportamento ao fechar', 'Close behavior')}>
          <button type="button" className={`${styles.choice} ${styles.choiceDisabled}`} disabled>
            <Power size={18} strokeWidth={1.9} aria-hidden="true" />
            <span className={styles.choiceText}>
              <strong>{tr('Manter o Core funcionando em segundo plano', 'Keep the Core running in the background')}</strong>
              <small>
                {tr(
                  'Indisponível nesta versão: o Core ainda não possui processo próprio. Nada é mantido em segundo plano.',
                  'Unavailable in this version: the Core has no separate process yet. Nothing is kept in the background.',
                )}
              </small>
            </span>
            <StatusPill tone="muted">{tr('Indisponível', 'Unavailable')}</StatusPill>
          </button>
          <button
            type="button"
            className={`${styles.choice} ${styles.choiceActive}`}
            aria-pressed={general.closeBehavior === 'exit'}
            onClick={() => void updateGeneral({ closeBehavior: 'exit' })}
          >
            <X size={18} strokeWidth={1.9} aria-hidden="true" />
            <span className={styles.choiceText}>
              <strong>{tr('Encerrar completamente o aplicativo e o Core', 'Fully close the app and the Core')}</strong>
              <small>
                {tr(
                  'Comportamento atual: fechar a janela encerra o ZENTRA Control Center.',
                  'Current behavior: closing the window closes ZENTRA Control Center.',
                )}
              </small>
            </span>
            <StatusPill tone="ok">{tr('Ativo', 'Active')}</StatusPill>
          </button>
        </div>
      </Card>

      <Card
        title={tr('Inicialização com o Windows', 'Start with Windows')}
        description={tr(
          'Iniciar o Core e iniciar a interface são opções diferentes, com mecanismos diferentes.',
          'Starting the Core and starting the interface are different options with different mechanisms.',
        )}
      >
        <SettingRow
          title={tr('Iniciar o Core com o Windows', 'Start the Core with Windows')}
          description={tr(
            'Indisponível: o Core ainda não tem executável próprio registrado nesta versão. Nenhuma entrada foi criada.',
            'Unavailable: the Core has no separate executable registered in this version. No entry was created.',
          )}
          help={tr(
            'Quando o Core existir como serviço ou executável próprio, esta opção será ligada ao mecanismo real dele.',
            'When the Core exists as a service or its own executable, this option will use its real mechanism.',
          )}
        >
          <Toggle checked={false} onChange={() => undefined} disabled label={tr('Iniciar o Core com o Windows', 'Start the Core with Windows')} />
        </SettingRow>

        <SettingRow
          title={tr('Iniciar a interface com o Windows', 'Start the interface with Windows')}
          description={
            startup.supported
              ? tr(
                  `Registra o executável atual (${startup.command}) na chave HKCU\\...\\Run do usuário. Estado lido do registro do Windows: ${startup.uiRegistered ? 'registrado' : 'não registrado'}.`,
                  `Registers the current executable (${startup.command}) under the user's HKCU\\...\\Run key. State read from the Windows registry: ${startup.uiRegistered ? 'registered' : 'not registered'}.`,
                )
              : startup.detail
          }
          help={tr(
            'Usa o mecanismo real do Windows (HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run). O estado exibido vem de uma consulta real ao registro.',
            'Uses the real Windows mechanism (HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run). The state comes from a real registry query.',
          )}
        >
          <Toggle
            checked={startup.uiRegistered}
            onChange={(next) => void toggleUiStartup(next)}
            disabled={!startup.supported || startupBusy || !nativeAvailable}
            label={tr('Iniciar a interface com o Windows', 'Start the interface with Windows')}
          />
        </SettingRow>
        {startupBusy ? (
          <p className={styles.inlineNote}>{tr('Atualizando o registro do Windows…', 'Updating the Windows registry…')}</p>
        ) : null}
        {startupMessage ? (
          <Notice
            tone={startupMessage.tone === 'ok' ? 'ok' : 'error'}
            icon={
              startupMessage.tone === 'ok' ? (
                <CircleCheck size={15} strokeWidth={2} aria-hidden="true" />
              ) : (
                <CircleAlert size={15} strokeWidth={2} aria-hidden="true" />
              )
            }
          >
            {startupMessage.text}
          </Notice>
        ) : null}

        <SettingRow
          title={tr('Criar atalho na área de trabalho', 'Create desktop shortcut')}
          description={tr(
            'Cria um atalho .lnk na área de trabalho apontando para o aplicativo em execução.',
            'Creates a .lnk shortcut on the desktop pointing to the running application.',
          )}
        >
          <Button
            variant="primary"
            icon={
              shortcutBusy ? (
                <LoaderCircle size={14} strokeWidth={2} className={styles.spin} aria-hidden="true" />
              ) : (
                <ArrowRight size={14} strokeWidth={2} aria-hidden="true" />
              )
            }
            disabled={shortcutBusy}
            onClick={() => void handleCreateShortcut()}
          >
            {shortcutBusy ? tr('Criando atalho…', 'Creating shortcut…') : tr('Criar atalho', 'Create shortcut')}
          </Button>
          {shortcutMessage ? (
            <Notice
              tone={shortcutMessage.tone}
              icon={
                shortcutMessage.tone === 'ok' ? (
                  <CircleCheck size={15} strokeWidth={2} aria-hidden="true" />
                ) : (
                  <CircleAlert size={15} strokeWidth={2} aria-hidden="true" />
                )
              }
            >
              {shortcutMessage.text}
            </Notice>
          ) : null}
        </SettingRow>
      </Card>

      <Card
        title={tr('Introdução', 'Introduction')}
        description={tr(
          'Mostrar as telas iniciais novamente na próxima abertura do aplicativo. Seus dados e configurações serão preservados.',
          'Show the initial screens again on the next app opening. Your data and settings will be preserved.',
        )}
      >
        <p className={styles.introDescription}>
          {tr(
            'Programa o aplicativo para exibir o fluxo de boas-vindas, termos e personalização novamente na próxima abertura. Não apaga nenhum dado.',
            'Schedules the app to show the welcome, terms and personalization flow again on the next opening. No data is deleted.',
          )}
        </p>
        <div className={styles.introControlRow}>
          <span className={styles.introControlLabel}>
            {tr('Mostrar introdução na próxima abertura', 'Show introduction on the next opening')}
          </span>
          <Toggle
            checked={!general.onboardingCompleted}
            onChange={(next) => void handleToggleIntro(next)}
            disabled={revisitBusy || saving || !nativeAvailable}
            label={tr('Mostrar introdução na próxima abertura', 'Show introduction on the next opening')}
          />
        </div>
        {revisitMessage ? (
          <div className={styles.introFeedback}>
            <Notice
              tone={revisitMessage.tone}
              icon={
                revisitMessage.tone === 'ok' ? (
                  <CircleCheck size={15} strokeWidth={2} aria-hidden="true" />
                ) : (
                  <CircleAlert size={15} strokeWidth={2} aria-hidden="true" />
                )
              }
            >
              {revisitMessage.text}
            </Notice>
          </div>
        ) : null}
      </Card>

      <Card
        title={tr('Documentação', 'Documentation')}
        description={tr(
          'Termos de utilização, privacidade e licenças ficam em Sobre, separados das preferências.',
          'Terms of use, privacy and licenses are in About, separate from preferences.',
        )}
      >
        <SettingRow
          title={tr('Documentos legais', 'Legal documents')}
          description={tr(
            'Abre a categoria Sobre com os três documentos oficiais desta versão.',
            'Opens the About category with the three official documents of this version.',
          )}
        >
          <Button icon={<FileText size={14} strokeWidth={2} aria-hidden="true" />} onClick={() => setCategory('about')}>
            {tr('Abrir em Sobre', 'Open in About')}
          </Button>
        </SettingRow>
      </Card>

      <p className={styles.footnote}>
        <Monitor size={14} strokeWidth={1.9} aria-hidden="true" />
        <span>
          {tr(
            'Arquivo de preferências: settings.json na pasta de dados. O caminho real aparece em Dados e backups.',
            'Preferences file: settings.json in the data folder. The real path is shown in Data and backups.',
          )}{' '}
          <HelpTip
            text={tr(
              'Preferências e perfil visual são arquivos separados. Assim, cada um pode ser incluído ou restaurado de forma independente nos backups.',
              'Preferences and visual profile are separate files. Each can be included or restored independently in backups.',
            )}
          />
        </span>
      </p>
    </>
  );
}
