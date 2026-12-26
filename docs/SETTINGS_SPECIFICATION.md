# Especificação de Configurações — ZENTRA 2.0

**Projeto:** ZENTRA 2.0 (ZENTRA Control Center)
**Escopo:** arquivos de configuração, campos, defaults, validação, tema/acento, localização e fluxo de gravação.
**Sanitização:** caminhos relativos ou variáveis de ambiente; sem nomes de usuário, credenciais ou chaves.

---

## 1. Arquivos

| Arquivo | Onde fica | Conteúdo |
|---|---|---|
| `settings.json` | Pasta de dados | Preferências gerais e estado de onboarding/termos/versão |
| `appearance.json` | Pasta de dados | Perfil visual: tema e cor de destaque |
| `data-location.txt` | Pasta de configuração (fora da pasta de dados) | Ponteiro com o caminho absoluto da pasta de dados escolhida pelo usuário |

- **Pasta de configuração:** `%APPDATA%\zentra-control-center` (ou `ZENTRA_APP_CONFIG_DIR`, usado em testes).
- **Pasta de dados:** resolvida nesta ordem: `ZENTRA_DATA_DIR` → pasta temporária de prévia (quando flag de prévia ativa) → caminho em `data-location.txt` (se existir e não estiver vazio) → pasta de configuração.
- Quando o usuário escolhe a própria pasta de configuração (ou a pasta padrão), o `data-location.txt` é removido.
- `ZENTRA_DATA_DIR`, quando definido, tem prioridade e **bloqueia** a troca de pasta pela interface (`data_folder_set` devolve erro).

### Conteúdo da pasta de dados

```
%APPDATA%\zentra-control-center\        (ou pasta escolhida)
  settings.json                          preferências gerais
  appearance.json                        perfil visual
  backups/                               backups .zentra-backup e pastas migration-*
  logs/                                  diagnostics.log (quando o log está ligado)
  manifests/                             manifestos de clientes em tempo de execução (*.client.json)
  exports/                               exportações locais de diagnóstico
  providers.json / routing.json / sessions/   listados em storage_info (reservados; sem controles reais)
```

`data-location.txt` fica na **pasta de configuração** (por padrão a mesma pasta de dados), não dentro da subpasta escolhida.

---

## 2. `settings.json` — preferências gerais

Estrutura: objeto `GeneralSettings` serializado em `camelCase` (JSON formatado com 2 espaços, UTF-8 sem BOM).

| Campo | Tipo | Default | Valores aceitos / semântica |
|---|---|---|---|
| `schemaVersion` | número inteiro | `1` (`SETTINGS_SCHEMA_VERSION`) | Sempre normalizado para `1` na validação |
| `language` | texto | `"pt-BR"` | `"pt-BR"` ou `"en"`; outros valores são rejeitados |
| `showTooltips` | booleano | `true` | Dicas contextuais na interface |
| `closeBehavior` | texto | `"exit"` | Apenas `"exit"`; "manter em segundo plano" ainda não existe (o Core não tem processo próprio) |
| `diagnosticsEnabled` | booleano | `false` | Liga o log estruturado em `logs/diagnostics.log`; desligado por padrão |
| `diagnosticsLevel` | texto | `"info"` | `"error"`, `"warn"`, `"info"`, `"debug"` |
| `onboardingCompleted` | booleano | `false` | `true` após concluir o onboarding |
| `termsAcceptedVersion` | texto | `""` | Versão dos termos aceite; versão atual: `2.0-2026-12-19b` (`TERMS_VERSION`) |
| `lastSeenVersion` | texto | `""` | Última versão em que as novidades foram vistas/dispensadas (gate de novidades e detecção de atualização) |
| `migrationBackupCompleted` | booleano | `false` | Marca de que o backup da migração 1.x → 2.0 foi concluído e conferido |
| `whatsNewDisabled` | booleano | `false` | `true` = não mostrar novidades automaticamente nas próximas versões |

Campos ausentes no JSON recebem o default (`#[serde(default)]` em todos os campos).

---

## 3. `appearance.json` — perfil visual

Estrutura: objeto `AppearanceSettings` em `camelCase`.

| Campo | Tipo | Default | Valores aceitos / semântica |
|---|---|---|---|
| `schemaVersion` | número inteiro | `1` | Normalizado para `1` na validação |
| `theme` | texto | `"dark"` | Validação aceita `"dark"`, `"light"`, `"system"`, `"custom"`. A UI oferece apenas **Escuro** e **Claro**; na aplicação, somente `"light"` resulta em tema claro — qualquer outro valor cai em escuro (`App.tsx`) |
| `accentColor` | texto | `"#8b5cf6"` | Hex `#RRGGBB` (7 caracteres, `#` + 6 hexadecimais); qualquer outro formato é rejeitado |

---

## 4. Validação e fallback

### Ao salvar (`settings_save`)

1. `GeneralSettings::validate` normaliza `schemaVersion=1` e rejeita:
   - idioma fora de `pt-BR` / `en`;
   - `closeBehavior` diferente de `exit` (mensagem explica que o Core não tem processo próprio);
   - nível de diagnóstico fora de `error`/`warn`/`info`/`debug`.
2. `AppearanceSettings::validate` normaliza `schemaVersion=1` e rejeita:
   - tema fora de `dark`/`light`/`system`/`custom`;
   - cor de destaque fora de `#RRGGBB`.
3. Erro de validação → o comando devolve `Err(mensagem clara)` e **nada é gravado**; a UI mostra a mensagem em `saveError`.
4. Sucesso → gravação atômica e registro do evento `save-general` no log (quando o log está ligado).

### Ao carregar (`settings_load`)

| Situação | Resultado |
|---|---|
| Arquivo ausente | Defaults, sem aviso |
| JSON válido e campos válidos | Valores carregados, sem aviso |
| JSON inválido (sintaxe quebrada, **inclui UTF-8 com BOM**) | Defaults + aviso em `bundle.warnings` (`"settings.json não pôde ser lido: ... Valores padrão aplicados."`) |
| JSON válido com valor inválido | Defaults + aviso (`"settings.json inválido: ... Valores padrão aplicados."`) |

- O fallback é **por arquivo**: um `settings.json` inválido não força o fallback de `appearance.json`, e vice-versa. O aviso de cada arquivo entra em `warnings`.
- O app grava sempre UTF-8 **sem BOM**; arquivos editados externamente com BOM caem no fallback de defaults (limitação conhecida, registrada no diário).
- Campos desconhecidos no JSON são ignorados pelo `serde` (compatibilidade para frente); campos ausentes recebem o default.

---

## 5. Tema e cor de destaque

### Tema

- `App.tsx` aplica `document.documentElement.dataset.theme = 'light' | 'dark'` em `useLayoutEffect`, conforme `bundle.appearance.theme` (`'light'` → claro; restante → escuro).
- `src/styles/global.css` define o tema escuro em `:root, [data-theme='dark']` e o claro em `:root[data-theme='light']`, com os mesmos nomes de token. Tokens incluem fundo/superfícies (`--bg`, `--panel`, `--panel-soft`, `--panel-soft-hover`, `--field`, `--field-focus`, `--sidebar-bg`, `--control-bg`, `--control-bg-hover`, `--control-bg-alt`, `--toggle-off`), texto (`--text`, `--heading`, `--text-strong`, `--text-soft`, `--muted`, `--muted-2`, `--disabled`), acento (`--accent`, `--accent-2`, `--accent-hover`, `--accent-strong`, `--accent-bright`, `--accent-soft*`, `--accent-border*`, `--accent-ring`, `--accent-glow`, `--accent-icon`, `--accent-text*`, `--accent-contrast`, `--on-accent`), acento derivado (`--accent-grad-a`, `--accent-grad-b`, `--eyebrow`, `--avatar-bg`, `--chip-bg`, `--chip-text`, `--brand-star`), bordas/superfícies (`--border`, `--border-strong`, `--surface-1..4`, `--inset`, `--overlay`, `--shadow*`), estados (`--success*`, `--warning*`, `--danger*`), rolagem e seleção (`--scrollbar*`, `--selection-bg`, `--selection-text`).
- Splash, onboarding e termos ficam em escopo escuro forçado (`data-theme="dark"`).

### Cor de destaque

- Valor padrão `#8b5cf6`: as variáveis inline são removidas do `<html>` e valem os tokens do tema em `global.css`.
- Valor diferente do padrão: `App.tsx` calcula e aplica **23 variáveis CSS inline** no elemento raiz: `--accent`, `--accent-2`, `--accent-hover`, `--accent-strong`, `--accent-bright`, `--accent-soft`, `--accent-soft-faint`, `--accent-soft-strong`, `--accent-border`, `--accent-border-strong`, `--accent-ring`, `--accent-glow`, `--accent-grad-a`, `--accent-grad-b`, `--selection-bg`, `--eyebrow`, `--avatar-bg`, `--chip-bg`, `--chip-text`, `--accent-text`, `--accent-text-soft`, `--accent-text-strong`, `--accent-icon`.
- As variantes são derivadas por mistura com branco/preto e canal alfa (`mixWith`, `alphaHex`); `--accent-text*` e `--accent-icon` usam clareamento no tema escuro e escurecimento no claro.
- A mudança é aplicada na hora e persiste em `appearance.json` ao salvar.

---

## 6. Fluxo de gravação e leitura

```
UI (GeneralPanel / SettingsView / OnboardingFlow)
  └─ useSettingsBundle.updateGeneral / updateAppearance
       └─ prototypeBridge.saveSettings(general, appearance)
            └─ invoke('settings_save', { general, appearance })
                 └─ settings::settings_save
                      └─ save_bundle_at(data_dir(), general, appearance)
                           ├─ save_general_at  → validate → JSON pretty → atomic_write(settings.json)
                           │                   + diagnostics::record("save-general")
                           ├─ save_appearance_at → validate → JSON pretty → atomic_write(appearance.json)
                           └─ load_bundle_at → devolve SettingsBundle (general, appearance, startup, storage, warnings)
```

- **Leitura:** `settings_load` → `load_bundle()` → `load_bundle_at(&data_dir())` → lê `settings.json` e `appearance.json` com fallback de defaults e coleta `warnings`; anexa `appVersion`, `startup` (`StartupStatus`) e `storage` (`StorageInfo`).
- **Gravação atômica (`atomic_write`):** cria pastas pai se faltarem, grava em `<arquivo>.tmp-<pid>`, chama `sync_all`, renomeia sobre o destino; em erro de renomeação remove o temporário e devolve erro.
- **Onboarding:** `onboarding_apply` valida (onboarding concluído + termos atuais), grava o bundle na pasta alvo (padrão ou escolhida), grava/remova `data-location.txt` e aplica o início com Windows; em prévia, grava só na pasta temporária.
- **Troca de pasta em Geral:** `data_folder_set` → `change_data_folder_at` copia `settings.json` e `appearance.json` para a nova pasta, atualiza o ponteiro e devolve o bundle; backups, logs e demais arquivos antigos não são movidos.
- **Novidades:** `whats_new_dismiss(disabled)` grava `lastSeenVersion = APP_VERSION` e `whatsNewDisabled`.
- **Atalho e startup:** `create_desktop_shortcut` e `startup_set_ui` não alteram `settings.json`; o estado real do startup vem do registro do Windows (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).

---

## 7. Relação com backups

- `settings.json` e `appearance.json` são categorias do backup `.zentra-backup` v2 (pacote cifrado por DPAPI com `headerHash`, `manifest` e `payload_b64`), restaurados por categoria com rollback e backup de segurança `pre-restore-*`.
- A retenção mantém 10 backups por pool (`backup` e `pre-restore` separados); pastas `migration-*` são permanentes.
- Detalhes completos em `docs/BACKUP_AND_RESTORE.md`.

---

## 8. Testes relacionados

Em `settings.rs` (`cargo test` na pasta `src-tauri`):
- `defaults_are_safe_and_logging_is_off` — defaults e log desligado.
- `save_and_reload_roundtrip` — gravação e recarga de geral + aparência.
- `light_theme_persists_in_appearance_json` — tema claro gravado e recarregado.
- `rejects_invalid_values` — rejeição de idioma, `closeBehavior` e cor inválidos.
- `corrupt_settings_fall_back_to_defaults_with_warning` — JSON quebrado → defaults + aviso.
- `storage_info_reports_missing_and_then_writable` — estados da pasta de dados.
- `legal_documents_are_available` — documentos legais embutidos.
- `data_location_pointer_roundtrip_and_default_reset` — ponteiro `data-location.txt`.
- `onboarding_fields_roundtrip_in_settings_json` — campos de onboarding/termos/novidades.
- `create_desktop_shortcut_creates_lnk_in_temp_dir` — atalho `.lnk` em pasta temporária (Windows).

Também em `onboarding.rs`: `apply_saves_preferences_to_current_folder_without_pointer`, `apply_custom_folder_writes_pointer_and_can_reset_to_default`, `dismiss_whats_new_records_version_and_checkbox` e `change_data_folder_carries_preferences_and_updates_pointer`.
Fluxos visuais: seção 6 (ONB-08, ONB-20, ONB-21, ONB-22) e seção 10 (B1B-01).
