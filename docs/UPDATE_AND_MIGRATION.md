# Atualização e Migração — ZENTRA 2.0

**Projeto:** ZENTRA 2.0 (ZENTRA Control Center)
**Escopo:** identidade de versão, contexto de arranque, splash, onboarding, migração 1.x → 2.0, atualização 2.x → 2.y e rollback.
**Sanitização:** caminhos relativos ou variáveis de ambiente; sem nomes de usuário, credenciais ou chaves.

---

## 1. Versionamento

| Identidade | Formato | Valor atual | Onde é usada |
|---|---|---|---|
| Versão pública | 4 partes (`MAJOR.MINOR.PATCH.BUILD`) | `2.1.1.0` | UI, `prototype_info.version`, `whatsNew.ts`, rodapé |
| SemVer interno | 3 partes | `2.1.1` | `prototype_info.semver`, texto de Configurações > Sobre |
| Build de teste | base + `-teste.N` | `2.1.1-teste.1` | `package.json`, `src-tauri/Cargo.toml`, `tauri.conf.json`, `APP_VERSION` (`settings.rs`), janela |

- `app_version_base(version)` extrai a base numérica antes do primeiro `-`: `2.1.1.0-teste.1` → `2.1.1.0`.
- `lib.rs` mantém `version: "2.1.1.0"` e `semver: "2.1.1"` (teste `prototype_info_keeps_public_identity_and_offline_mode`).
- `src/data/whatsNew.ts` guarda apenas versões públicas de base (`2.1.1.0`, `2.1.0.0`, `2.0.0.0`, `1.0.1.10`, `1.0.1.0`). **Build de teste não recebe entrada própria de novidades**: o gate compara a base numérica, então `2.1.1-teste.1` e `2.1.1.0` são a mesma versão para fins de novidades e de detecção de atualização.
- `package-lock.json` mantém `2.1.1` (SemVer).

---

## 2. Contexto de arranque (splash)

A detecção é feita em `src-tauri/src/splash.rs` (`detect_startup_context_at`), consultada pelo comando `splash_context`.

| Contexto (`kind`) | Quando é detectado | `previous_version` | `migration_path` |
|---|---|---|---|
| `new` | Sem `settings.json` válido concluído e sem legado 1.0.1.10 detectado | `null` | `null` |
| `migration` | Sem `settings.json` válido concluído (ou `onboardingCompleted=false`) e legado detectado (`settings.json` e/ou `data\providers.json` válidos em `%LOCALAPPDATA%\ZENTRA Manager API` ou `ZENTRA_LEGACY_DATA_DIR`) | `null` | pasta do legado |
| `update` | `settings.json` válido com `onboardingCompleted=true` e `lastSeenVersion` não vazio com base diferente da versão atual (`app_version_base(anterior) != app_version_base(APP_VERSION)`) | valor de `lastSeenVersion` | `null` |
| `normal` | `settings.json` válido com `onboardingCompleted=true` e `lastSeenVersion` vazio ou com a mesma base | `null` | `null` |

- `skip=true` (flag `--skip-splash` ou `ZENTRA_SKIP_SPLASH=1|true|yes`) faz `App.tsx` pular o splash e seguir para onboarding/painel.
- Flags de prévia: `--preview-splash=new|update|migration` (ou `ZENTRA_PREVIEW_SPLASH`), `--preview-onboarding`, `--preview-migration`, `--preview-whatsnew`, `ZENTRA_ONBOARDING_PREVIEW=1`. Essas flags usam pasta temporária em `%TEMP%\zentra-onboarding-preview\` e nunca tocam `%APPDATA%` real, ponteiro, registro do Windows ou legado real.
- A detecção do legado é **somente leitura** (`detect_legacy_at`) e exige JSON válido em arquivo conhecido.

---

## 3. Splash: telas, etapas e operações reais

A tela `SplashScreen.tsx` mostra uma abertura ("Bem-vindo ao ZENTRA" / "Iniciar →", com seletor PT-BR/EN) e só executa as etapas depois do clique em "Iniciar →". Cada etapa chama `splash_step(kind, step)`, faz uma operação real e devolve `status` (`ok`/`failed`), `message`, `detail` e `duration_ms`; o resultado é registrado no log de diagnóstico (componente `splash`, operação `<kind>/<step>`).

| Contexto | Etapas (na ordem) | Mensagem na UI (PT/EN) | Operação real |
|---|---|---|---|
| `new` | `prepare_environment` | Preparando seu ambiente / Preparing your environment | Cria a pasta de dados, testa escrita e grava `settings.json` + `appearance.json` padrão se não existirem (preserva existentes) |
| `new` | `verify_components` | Verificando componentes / Checking components | Confere WebView2 no registro do Windows, presença/tamanho do EXE em execução e recursos da interface embutidos (`index.html` e `/assets/`) |
| `new` | `load_interface` | Carregando interface / Loading interface | Confere recursos embutidos e lê preferências (`language`, `theme`) |
| `update` | `check_previous_version` | Verificando a versão anterior / Checking the previous version | Lê `settings.json` e registra a versão anterior e o `schemaVersion` |
| `update` | `prepare_components` | Preparando seus componentes / Preparing your components | Lê e valida `settings.json` e `appearance.json`; falha se houver avisos de leitura |
| `update` | `apply_updates` | Finalizando a atualização / Finishing the update | Normaliza `schemaVersion` para o atual, grava `lastSeenVersion = app_version_base(APP_VERSION)` e confirma a gravação |
| `migration` | `verify_previous_install` | Verificando informações existentes / Checking existing information | Valida `settings.json` e/ou `data\providers.json` do legado como JSON legível |
| `migration` | `prepare_components` | Preparando seu ambiente / Preparing your environment | Cria a pasta de dados, arquivos padrão 2.0 se faltarem e a pasta `backups/` |
| `migration` | `prepare_migration` | Protegendo seus dados / Protecting your data | Cria backup somente leitura `backups/migration-<carimbo>/` com `manifest.json` e SHA-256; se `providers.json` tiver credenciais, a cópia é protegida por DPAPI (`.dpapi`); confere integridade e grava `migrationBackupCompleted=true`; idempotente (reaproveita backup íntegro existente) |

- **Tempo mínimo visual:** não há atraso artificial no código. O tempo do splash é o das operações reais, mais o tempo de leitura da UI; cada etapa registra `duration_ms`. O usuário controla o início pelo botão "Iniciar →".
- Antes de rodar as etapas, o idioma escolhido no splash é gravado via `settings_load` + `settings_save`.
- Em falha de etapa: a UI mostra mensagem amigável (o detalhe técnico fica só no log) e oferece "Tentar novamente". No caso de migração, a mensagem garante que nenhum dado antigo foi alterado.
- Ao concluir o splash, `App.tsx` recarrega configurações e estado do onboarding.

---

## 4. Onboarding pós-splash

Componente: `src/components/onboarding/OnboardingFlow.tsx` (etapas `welcome`, `migration`, `terms`, `terms-reaccept`, `personalization`, `whatsnew-migration`, `whatsnew-update`, `whatsnew-preview`).

| Origem | Sequência de etapas |
|---|---|
| Instalação nova | Boas-vindas → Termos 2.0 → Personalização → painel principal (novidades **não** são mostradas) |
| Migração detectada | Aviso ("O ZENTRA evoluiu") → Termos 2.0 → Personalização → Novidades (`whatsnew-migration`) → painel principal |
| Atualização (`splash kind=update`) | Novidades uma vez na sessão (`whatsnew-update`), se `whatsNewDisabled=false` → painel principal |
| Já configurado | Direto ao painel |
| Termos com versão antiga (`termsAcceptedVersion != TERMS_VERSION`) | Re-aceite (`terms-reaccept`) → painel |
| Retomada após fechar no meio (termos já aceites, `onboardingCompleted=false`) | Direto à Personalização |
| "Migrar depois" no aviso | Painel sem concluir onboarding; o aviso reaparece no próximo arranque |

- **Termos:** texto embutido (`docs/legal/TERMS.md` / `docs/legal/TERMS.en.md`), versão interna `2.0-2026-12-19b` (`TERMS_VERSION`); aceite obrigatório; "Recusar e sair" encerra o processo sem gravar `settings.json`.
- **Personalização:** pasta de dados (com seletor nativo), idioma PT-BR/EN, "Iniciar com o Windows" (desligado por padrão), comportamento ao fechar (só "Fechar o aplicativo"; bandeja não existe nesta versão com aviso na tela). "Concluir e abrir o ZENTRA" chama `onboarding_apply` (`onboardingCompleted=true`, `termsAcceptedVersion` atual, grava pasta/ponteiro e startup).
- **Novidades:** histórico em `src/data/whatsNew.ts`; checkbox "Não mostrar novidades automaticamente nas próximas versões" desmarcado por padrão; fechar grava `lastSeenVersion` e `whatsNewDisabled` (`whats_new_dismiss`). Também acessível em Configurações > Sobre > "Ver novidades".
- **Gate "novidades 1x por versão":** a detecção de atualização compara `app_version_base(lastSeenVersion)` com `app_version_base(APP_VERSION)`. Como o splash no contexto `update` grava `lastSeenVersion = app_version_base(APP_VERSION)`, a sessão seguinte já abre em `normal` (sem splash e sem novidades), salvo nova mudança de versão ou termos.

---

## 5. Migração 1.0.1.10 → 2.0

Fonte legada (somente leitura): `%LOCALAPPDATA%\ZENTRA Manager API` (override de teste: `ZENTRA_LEGACY_DATA_DIR`).

| Item | Comportamento |
|---|---|
| Legado `settings.json` | Validado como JSON e copiado para `backups/migration-<carimbo>/legacy-settings.json` (somente leitura; original intacto) |
| Legado `data\providers.json` | Validado como JSON e copiado para `backups/migration-<carimbo>/legacy-data-providers.json`; se contiver campos de segredo, a cópia é cifrada por DPAPI e gravada como `legacy-data-providers.dpapi` |
| Manifesto do backup | `manifest.json` com `createdAt`, `sourceVersion: "1.0.1.10"`, nome, origem, bytes e SHA-256 de cada arquivo; integridade conferida antes de marcar conclusão |
| Marcador | `migrationBackupCompleted=true` em `settings.json` somente após o backup existir e a integridade conferir |
| Pasta de dados 2.0 | Criada com `settings.json` e `appearance.json` padrão (sem provedores importados) |
| Legado 1.x | **Nunca alterado**: nenhum arquivo é movido, editado ou apagado |
| Provedores/chaves 1.x | **Não são importados automaticamente** nesta versão (a importação depende do Core; ver limitações) |

---

## 6. Atualização 2.x → 2.y

- Sempre atualiza sobre os arquivos existentes; não há reescrita do zero nem perda de preferências.
- O splash `update` confere a versão anterior, valida `settings.json`/`appearance.json` e grava `schemaVersion = SETTINGS_SCHEMA_VERSION` atual em `settings.json`, além de `lastSeenVersion = app_version_base(APP_VERSION)`.
- Campos novos em `GeneralSettings`/`AppearanceSettings` entram com `#[serde(default)]`; campos ausentes recebem o default e campos desconhecidos são ignorados na desserialização.
- Mudança futura de schema exige incremento de `SETTINGS_SCHEMA_VERSION` e código de migração de schema no carregamento/atualização (hoje `SETTINGS_SCHEMA_VERSION = 1`; o passo `apply_updates` já normaliza o valor).
- Valores inválidos em arquivo existente caem no fallback de defaults com aviso (ver `docs/SETTINGS_SPECIFICATION.md`).

---

## 7. Rollback e proteção dos dados

- A restauração de backup cria antes um backup de segurança `pre-restore-<carimbo>.zentra-backup` no formato v2 (DPAPI, `headerHash`, `manifest`, `payload_b64`), que pode ser usado para voltar ao estado anterior.
- A restauração é por categoria, com rollback em caso de falha parcial; o backup em uso e o backup recém-criado nunca são apagados pela retenção.
- Retenção: 10 arquivos mais recentes por pool (`backup` e `pre-restore` separados); pastas `migration-*` são permanentes.
- Backups v1 legados continuam restauráveis com aviso.
- Backup v2 não é portável entre contas Windows diferentes (DPAPI). Detalhes em `docs/BACKUP_AND_RESTORE.md`.

---

## 8. Limitações conhecidas

- **Importação automática de provedores/chaves 1.x não implementada:** a migração apenas cria o backup conferido do legado e prepara a pasta 2.0; a UI informa que a transição será concluída quando o Core existir.
- **Sem instalador nem atualização automática:** o update é a substituição do EXE; não há checagem de versão online (o app não acessa a rede).
- **Tema do splash/onboarding:** permanecem em escopo escuro forçado; não acompanham o tema claro nem a cor de destaque.
- **"Minimizar para a bandeja":** indisponível até existir bandeja nativa.
- **Arquivos com BOM UTF-8:** `settings.json`/`appearance.json` editados externamente com BOM caem no fallback de defaults.
- **Prévias:** flags de prévia gravam em pasta temporária e são apenas para teste/demonstração; não substituem os fluxos reais.

---

## 9. Testes relacionados

- Testes de onboarding cobertos por testes unitários em `splash.rs` e `onboarding.rs` (listados acima).
- Testes unitários em `splash.rs`: `preview_and_skip_flags_are_parsed`, `detects_new_update_migration_and_normal_contexts` e os testes das etapas reais e do backup de migração (inclui DPAPI e rejeição de backup sem manifesto/hash divergente).
- Testes unitários em `onboarding.rs`: `preview_mode_parses_flags_and_env`, `legacy_detection_is_read_only_and_requires_known_files`, `apply_requires_terms_and_completion`, `apply_saves_preferences_to_current_folder_without_pointer`, `apply_custom_folder_writes_pointer_and_can_reset_to_default`, `preview_apply_ignores_custom_folder_and_never_writes_pointer`, `dismiss_whats_new_records_version_and_checkbox`, `state_reports_terms_and_migration_flags`, `change_data_folder_carries_preferences_and_updates_pointer`.
- Testes em `settings.rs`: `onboarding_fields_roundtrip_in_settings_json`, `light_theme_persists_in_appearance_json`, `data_location_pointer_roundtrip_and_default_reset` e demais testes de validação/fallback.

---

## 10. Referências

- `docs/ARCHITECTURE.md` — visão geral do app e comandos Tauri.
- `docs/SETTINGS_SPECIFICATION.md` — campos, defaults e validação.
- `docs/BACKUP_AND_RESTORE.md` — formato de backup, restauração e retenção.
