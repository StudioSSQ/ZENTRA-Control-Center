# Arquitetura — ZENTRA Control Center 2.0

**Projeto:** ZENTRA 2.0 (ZENTRA Control Center)
**Status:** documento de referência do código atual (protótipo 2.1.0.0 / build de teste 2.1.0-teste.1).
**Sanitização:** caminhos relativos ao projeto; sem nomes de usuário, credenciais, tokens ou chaves.

---

## 1. Produto e stack

O ZENTRA Control Center é o aplicativo de desktop local da geração ZENTRA 2.0. Ele reúne configurações, backup/restauração, diagnóstico, conexão com aplicativos clientes e parte demonstrativa do painel.

| Camada | Tecnologia | Versão observada |
|---|---|---|
| Interface nativa | Rust + Tauri | Tauri 2 (`tauri` 2, `tauri-plugin-dialog` 2) |
| Frontend | React + TypeScript | React 19.3.1, TypeScript 7.1.2 |
| Build web | Vite | 8.4.4 |
| API nativa (JS) | `@tauri-apps/api` | 2.13.0 |
| Ícones | `lucide-react` | 1.94.0 |
| Criptografia local (backup) | `windows` (DPAPI) | 0.62 |
| Hash | `sha2` | 0.11 |

- O app é **offline**: sem telemetria, sem chamada de casa e sem conexão externa. O campo `network` de `prototype_info` é `false`.
- Em execução web pura (`vite` sem Tauri), a interface abre em prévia e informa "Prévia web • sem camada nativa"; as funções nativas devolvem `ok=false` com mensagem tratada.

### Identidade de versão

| Identidade | Valor atual | Onde aparece |
|---|---|---|
| Versão pública (4 partes) | `2.1.0.0` | UI, `prototype_info`, `whatsNew.ts`, `APP_VERSION` (`2.1.0.0-teste.1` no build de teste) |
| SemVer interno (3 partes) | `2.1.0` | `prototype_info.semver`, rodapé, `package-lock.json` |
| Build de teste | sufixo `-teste.N` | `package.json`, `src-tauri/Cargo.toml`, `tauri.conf.json`, `APP_VERSION` |

Detalhes de atualização e migração estão em `docs/UPDATE_AND_MIGRATION.md`.

---

## 2. Estrutura de pastas

```
raiz do projeto/
  package.json, package-lock.json, tsconfig*.json, vite.config.ts, index.html
  src/                         frontend React/TypeScript
    App.tsx, main.tsx, types.ts
    components/                painel, sidebar, modais, onboarding
      onboarding/              SplashScreen, OnboardingFlow, WhatsNew*
      settings/                SettingsView, GeneralPanel, DataBackupPanel, DiagnosticsPanel, SettingsUi, SettingsContext
    hooks/                     useSettingsBundle, useDemoDashboard
    lib/                       prototypeBridge (IPC), demoEngine
    data/                      demoData, whatsNew
    styles/global.css          tokens de tema (escuro/claro)
    assets/brand/              marca e ícones
  src-tauri/                   backend Rust/Tauri
    Cargo.toml, build.rs, tauri.conf.json
    src/main.rs, lib.rs        ponto de entrada e registro de comandos
    src/settings.rs            preferências, perfil visual, pasta de dados, startup
    src/backup.rs              backups .zentra-backup v1/v2, DPAPI, retenção
    src/diagnostics.rs         log estruturado, saúde, reparos, exportação
    src/connectivity.rs        manifestos e detecção de clientes (OpenCode, Goose)
    src/onboarding.rs          estado do onboarding, termos, pasta, novidades
    src/splash.rs              contexto de arranque e etapas reais do splash
    manifests/                 manifestos embutidos de clientes (*.client.json)
    icons/                     ícones do app
  docs/                        documentação técnica e legal
  dist/                        saída do `npm run build` (embutida no EXE)
```

- Artefatos de build (Cargo target) ficam fora do projeto, em cache local de build (fora do projeto).
- Backups de edição ficam em `_backups/<etapa>_<carimbo>/`.
- Relatórios de auditoria ficam fora da árvore do projeto.
- Dados de execução do usuário ficam fora da árvore do projeto (ver `docs/SETTINGS_SPECIFICATION.md`).

---

## 3. Frontend

### 3.1 Componentes principais

| Componente | Papel |
|---|---|
| `App.tsx` | Portão de entrada (splash → onboarding/termos → painel), tema e acento, navegação por seções |
| `Sidebar.tsx` | Navegação (Visão geral, Aplicativos, Provedores, Atividade, Configurações) e versão |
| `Topbar.tsx`, `CoreCard.tsx`, `StatCard.tsx` | Cabeçalho e cartões da Visão geral (dados demonstrativos) |
| `ProviderTable.tsx`, `ProviderModal.tsx`, `ConfirmModal.tsx` | Tabela e modais de provedores (demonstrativo, em memória) |
| `ActivityFeed.tsx` | Lista de atividades demonstrativas |
| `ConnectedApps.tsx` | Tela Aplicativos: inventário real, manifestos, importar/adicionar cliente, leitura de sessões OpenCode |
| `onboarding/SplashScreen.tsx` | Tela de entrada com etapas reais por contexto (`new`, `update`, `migration`) |
| `onboarding/OnboardingFlow.tsx` | Fluxo de primeiro acesso: boas-vindas, aviso de migração, termos, personalização, novidades |
| `onboarding/WhatsNewHistory.tsx`, `WhatsNewDialog.tsx` | Histórico de novidades (fluxo e Configurações > Sobre) |
| `settings/SettingsView.tsx` | Shell de Configurações (9 categorias), Aparência, Atualizações, Sobre |
| `settings/GeneralPanel.tsx` | Idioma, dicas, pasta de dados, iniciar com Windows, atalho, comportamento ao fechar |
| `settings/DataBackupPanel.tsx` | Lista, criação, inspeção e restauração de backups |
| `settings/DiagnosticsPanel.tsx` | Log, saúde, reparos e exportação de diagnóstico |
| `settings/SettingsUi.tsx` | Componentes visuais de Configurações (Card, SettingRow, Toggle, Pill, Notice, Button) |
| `settings/SettingsContext.tsx` | Contexto que entrega o bundle de configurações aos painéis |

### 3.2 Hooks e dados

- `useSettingsBundle.ts` — carrega o bundle nativo (`settings_load`) e expõe `updateGeneral`, `updateAppearance`, `reload`, `createDesktopShortcut`, estado de gravação e erro. Em prévia web, usa um bundle de fallback.
- `useDemoDashboard.ts` + `lib/demoEngine.ts` + `data/demoData.ts` — estado demonstrativo em memória (provedores, atividades, estatísticas).
- `data/whatsNew.ts` — histórico de novidades por versão (`WHATS_NEW_HISTORY`).

### 3.3 Estilo e tema

- CSS Modules por componente (`*.module.css`), com tokens globais em `src/styles/global.css`.
- Tema escuro padrão em `:root, [data-theme='dark']`; tema claro em `:root[data-theme='light']` com os mesmos nomes de variável (`--bg`, `--panel`, `--field`, `--text`, `--heading`, `--muted`, `--border`, `--accent*`, estados `--success*`, `--warning*`, `--danger*`, etc.).
- `App.tsx` aplica `document.documentElement.dataset.theme = 'light' | 'dark'` com `useLayoutEffect`, conforme `bundle.appearance.theme`.
- A cor de destaque (`appearance.accentColor`) gera 23 variáveis CSS inline quando difere de `#8b5cf6`; no valor padrão, as variáveis inline são removidas e valem os tokens do tema. A família derivada inclui `--accent-grad-a`, `--accent-grad-b`, `--eyebrow`, `--avatar-bg`, `--chip-bg`, `--chip-text` e `--brand-star`.
- Splash, onboarding e termos ficam em escopo escuro forçado (`data-theme="dark"`).

---

## 4. Backend (Rust / Tauri 2)

### 4.1 Módulos

| Módulo | Responsabilidade |
|---|---|
| `lib.rs` | Declara módulos, registra comandos, `prototype_info` e `app_exit`; plugin `dialog` |
| `settings.rs` | Preferências gerais e visuais, validação, pasta de dados e ponteiro, gravação atômica, startup do Windows (HKCU Run), atalho `.lnk`, informações de armazenamento, documentos legais embutidos |
| `backup.rs` | Formato `.zentra-backup` v1 (legado, restaurável com aviso) e v2 (DPAPI + `headerHash` + `manifest` + `payload_b64`), seleção por categoria, inspeção, restauração com rollback e backup de segurança `pre-restore-*`, retenção de 10 por pool, `migration-*` permanente |
| `diagnostics.rs` | Log estruturado desligado por padrão (rotação 2 MB), leitura/limpeza, verificação de saúde real, reparos seguros, exportação local |
| `connectivity.rs` | Manifestos versionados (embutidos + runtime), descoberta de clientes no Windows, escada de estados, verificação de conexão e leitura de metadados de sessões OpenCode |
| `onboarding.rs` | Estado do onboarding, detecção somente leitura do legado 1.0.1.10, aplicação das escolhas, troca de pasta de dados, dispensa de novidades, seletor nativo de pasta |
| `splash.rs` | Contexto de arranque (`new`/`update`/`migration`/`normal`), etapas reais do splash, backup de migração com manifesto SHA-256 e DPAPI |

### 4.2 Comandos Tauri registrados (`lib.rs`)

| Comando | Módulo | O que faz |
|---|---|---|
| `prototype_info` | `lib.rs` | Metadados estáticos: produto, versão pública, SemVer, modo, arquitetura, `network: false` |
| `app_exit` | `lib.rs` | Encerra o aplicativo com código 0 |
| `client_manifests` | `connectivity.rs` | Lista manifestos de clientes (embutidos + gravados na pasta de dados) |
| `client_inventory` | `connectivity.rs` | Detecção real de clientes instalados e escada de estados |
| `verify_client_connection` | `connectivity.rs` | Verifica a conexão de um cliente (OpenCode via HTTP local autenticado) |
| `opencode_list_sessions` | `connectivity.rs` | Lê somente metadados de sessões OpenCode (padrão 20, máximo 50) |
| `import_client_manifest` | `connectivity.rs` | Valida e grava um manifesto importado em `manifests/<id>.client.json` |
| `create_client_manifest` | `connectivity.rs` | Cria manifesto de cliente a partir do formulário da UI |
| `settings_load` | `settings.rs` | Carrega o bundle: geral, aparência, startup, armazenamento e avisos |
| `settings_save` | `settings.rs` | Valida e grava preferências gerais e perfil visual; devolve o bundle atualizado |
| `startup_set_ui` | `settings.rs` | Ativa/desativa o início da interface com o Windows (HKCU Run) |
| `create_desktop_shortcut` | `settings.rs` | Cria atalho `.lnk` na área de trabalho apontando para o EXE em execução |
| `storage_info` | `settings.rs` | Informa existência, permissão de escrita, tamanho e entradas da pasta de dados |
| `open_data_folder` | `settings.rs` | Abre no Explorer a pasta de dados (ou `backups`, `logs`, `exports`, `manifests`) |
| `legal_document` | `settings.rs` | Devolve termos (PT/EN), privacidade ou licenças embutidos |
| `onboarding_state` | `onboarding.rs` | Estado do onboarding: versão, termos aceites, legado detectado, prévia |
| `onboarding_apply` | `onboarding.rs` | Conclui o onboarding: valida, grava preferências, troca pasta e aplica startup |
| `whats_new_dismiss` | `onboarding.rs` | Grava `lastSeenVersion` e `whatsNewDisabled` |
| `pick_data_folder` | `onboarding.rs` | Abre seletor nativo de pasta (PowerShell WinForms, sem dependência nova) |
| `data_folder_set` | `onboarding.rs` | Troca a pasta de dados (copia preferências e grava o ponteiro) |
| `splash_context` | `splash.rs` | Detecta o contexto de arranque e sinaliza prévia/skip |
| `splash_step` | `splash.rs` | Executa uma etapa real do splash e registra resultado e duração |
| `backups_list` | `backup.rs` | Lista os backups disponíveis na pasta de dados |
| `backup_create` | `backup.rs` | Cria backup `.zentra-backup` v2 por categorias, com retenção por pool |
| `backup_inspect` | `backup.rs` | Inspeciona um backup (formato, integridade, categorias, credenciais) |
| `backup_restore` | `backup.rs` | Restaura categorias selecionadas com backup de segurança `pre-restore` |
| `diagnostics_read` | `diagnostics.rs` | Lê as entradas do log de diagnóstico (limite padrão 200) |
| `diagnostics_clear` | `diagnostics.rs` | Limpa o log de diagnóstico |
| `diagnostics_health` | `diagnostics.rs` | Executa verificação de saúde real da pasta e arquivos |
| `diagnostics_repair` | `diagnostics.rs` | Aplica reparo seguro para um problema identificado |
| `diagnostics_export` | `diagnostics.rs` | Exporta um pacote local de diagnóstico sanitizado |

---

## 5. Ponte IPC (frontend ↔ backend)

- `src/lib/prototypeBridge.ts` centraliza todas as chamadas com `callNative<T>(command, args)`:
  - importa `invoke` de `@tauri-apps/api/core` sob demanda;
  - devolve `{ ok: true, data }` ou `{ ok: false, error }` — nunca lança exceção para a UI;
  - em prévia web (sem Tauri), devolve `ok=false` com mensagem clara.
- O seletor de manifestos usa `@tauri-apps/plugin-dialog` (`open`), também dentro do bridge.
- `useSettingsBundle` consome `loadSettingsBundle` (`settings_load`) e `saveSettings` (`settings_save`) e mantém o bundle em estado React; `SettingsContext` distribui o hook aos painéis.
- Fluxo de gravação: UI → `updateGeneral`/`updateAppearance` → `saveSettings` → `settings_save` → `save_bundle_at` (validação, JSON formatado, `atomic_write`).
- Erros de validação voltam como texto para a UI (`saveError` ou `folderMessage`/`saveError` no painel); avisos de leitura chegam em `bundle.warnings`.

---

## 6. Fluxo de inicialização

1. `main.tsx` monta `<App />` e carrega `styles/global.css`.
2. `App.tsx` consulta em paralelo `settings_load`, `onboarding_state` e `splash_context`.
3. **Splash** (`splash_context.kind` diferente de `normal` e `skip=false`):
   - `new`: `prepare_environment` → `verify_components` → `load_interface`;
   - `update`: `check_previous_version` → `prepare_components` → `apply_updates`;
   - `migration`: `verify_previous_install` → `prepare_components` → `prepare_migration`.
   O usuário escolhe o idioma e clica em "Iniciar →"; cada etapa chama `splash_step` e faz operação real no disco/sistema. Em falha, a UI mostra mensagem amigável e permite "Tentar novamente".
4. **Onboarding** (quando `onboardingCompleted=false` ou termos desatualizados):
   - novo usuário: boas-vindas → termos → personalização → painel;
   - legado detectado: aviso → termos → personalização → novidades → painel ("Migrar depois" adia);
   - atualização: novidades uma vez na sessão, se não dispensadas;
   - termos com versão nova: re-aceite antes do painel.
5. **Painel principal**: `SettingsView` (Configurações) ou seções demonstrativas; `settings_load`/`settings_save` persistem preferências e perfil visual.
6. Fechar o app: `closeBehavior` atual só aceita `exit` (não há processo separado do Core nem bandeja).

Detalhes de versão, contexto e migração: `docs/UPDATE_AND_MIGRATION.md`.

---

## 7. Build e release

- `npm run build` — `tsc && vite build`; gera `dist/` (fallback de tipo e bundle). Rodar após cada edição de TSX/TS/CSS.
- `npm run tauri -- build` — build release do Tauri; embute `dist/` no EXE.
- Target Cargo (fora do projeto): cache local de build (fora do projeto); EXE em `release/zentra-control-center.exe`.
- Se o build falhar por lock do EXE aberto: fechar somente o ZENTRA-alvo (registrar PID) e repetir. Não encerrar processos OpenCode.
- Versão do EXE: `FileVersion`/`ProductVersion` vêm de `package.json`/`Cargo.toml`/`tauri.conf.json` (`2.1.0-teste.1`).
- `bundle.active=false`: não há instalador (MSI/NSIS) nesta fase.
- Testes: `cargo test` na pasta `src-tauri`; matriz manual interna (não pública nesta fase).

---

## 8. Real × demonstração

| Área | Estado | Observação |
|---|---|---|
| Configurações (geral, aparência, pasta de dados) | **Real** | `settings.json`, `appearance.json`, `data-location.txt` |
| Backups | **Real** | `.zentra-backup` v1/v2 com DPAPI, retenção e restauração |
| Diagnóstico | **Real** | log local, saúde, reparos, exportação |
| Conexão de clientes | **Real** | detecção, manifestos, verificação OpenCode, metadados de sessões |
| Sessões OpenCode | **Real (metadados)** | somente leitura de id/título/datas/provedor/modelo; sem conteúdo |
| Provedores | **Demonstração rotulada** | em memória, sem rede |
| Roteamento | **Demonstração rotulada** | em memória |
| Atividade | **Demonstração rotulada** | lista fictícia |
| Estatísticas da Visão geral | **Demonstração rotulada** | números ilustrativos |
| Core (proxy local) | **Não implementado** | apenas desenho em `docs/CORE_DESIGN.md` |

O rótulo "Valor demonstrativo em memória" e o aviso de que o protótipo não mede requisições, latência ou disponibilidade aparecem na própria UI.

---

## 9. Decisões registradas

- **Proxy local (Core):** `docs/CORE_DESIGN.md` — identidade por (porta + auth), não PID; roteamento; endpoint local/remoto.
- **Fallback de provedor:** `docs/CORE_DESIGN.md` §2.5 — registrar evento, tentar próximo provedor, nunca esconder, configurável por provedor.
- **Open core / sem telemetria:** `docs/CORE_DESIGN.md` — 2.0 aberto nunca tem licença, telemetria ou chamada de casa; funcionalidades adicionais ficam de fora desta fase.
- **Multi-dispositivo:** `docs/CORE_DESIGN.md` §2.6 — LAN/Tailscale/VPN ou relay futuro do Pro.
- **Backup e restauração:** `docs/BACKUP_AND_RESTORE.md` — formato v2 DPAPI, rollback, retenção de 10 por pool, `migration-*` permanente.

---

## 10. Pontos em aberto

- Decisões do Core ainda não fechadas: `docs/CORE_DESIGN.md` §2.10 (porta padrão, auth por cliente, limite de clientes, ordem de fallback, exposição da Atividade, descoberta do Core, IPv6/interfaces).
- Importação automática de provedores/chaves do 1.0.1.10 não implementada (aguarda Core).
- Provedores, roteamento e atividade reais dependem do Core.
- Instalador (MSI/NSIS) fora do escopo atual.

---

## 11. Referências

- `docs/SETTINGS_SPECIFICATION.md` — arquivos, campos, defaults, validação e tema.
- `docs/UPDATE_AND_MIGRATION.md` — versionamento, splash, onboarding, migração e rollback.
- `docs/BACKUP_AND_RESTORE.md` — formato de backup, restauração, retenção.
- `docs/DIAGNOSTICS.md` — log e saúde.
- `docs/CLIENT_CONNECTIVITY.md` — clients e manifestos.
- `docs/CORE_DESIGN.md` — projeto do núcleo.
