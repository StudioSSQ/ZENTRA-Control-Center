# Diagnóstico e reparos — ZENTRA 2.0

Documento técnico do log estruturado, da verificação de saúde, dos reparos e da exportação local.
Caminhos relativos à raiz do repositório e à pasta de dados do usuário
(`%APPDATA%\zentra-control-center` ou `ZENTRA_DATA_DIR`).

---

## 1. Log estruturado

| Item | Valor |
|---|---|
| Arquivo | `<pasta de dados>/logs/diagnostics.log` |
| Formato | Uma linha JSON por evento (`LogEntry`, `src-tauri/src/diagnostics.rs`) |
| Campos | `timestamp`, `timestampMs`, `level`, `component`, `category`, `operation`, `traceId`, `requestId`, `result`, `durationMs`, `httpStatus`, `errorCode`, `cause`, `causeKind`, `attempts`, `fallback`, `correctiveAction`, `detail` |
| Níveis | `error`, `warn`, `info`, `debug`; o nível configurado grava eventos de nível igual ou mais alto |
| Estado padrão | **Desativado** (`diagnosticsEnabled = false` em `settings.json`) |
| Rotação | Ao passar de 2.000.000 bytes, o arquivo atual é renomeado para `diagnostics.1.log` e um novo `diagnostics.log` é iniciado |
| Privacidade | O código do módulo não grava credenciais, tokens, cabeçalhos de autorização nem conteúdo de conversas; `detail` é truncado em 600 caracteres |
| Limpeza | Botão **Limpar eventos da sessão** (`diagnostics_clear`) grava arquivo vazio e registra o evento de limpeza, se o nível permitir |

O log só registra eventos quando o usuário ativa o toggle em Configurações → Diagnóstico.
A leitura na UI (`diagnostics_read`) devolve as linhas mais recentes (limite padrão 200, máximo 1.000) e
conta linhas inválidas ignoradas.

A rotação para `diagnostics.1.log` **não** é incluída no backup `.zentra-backup` (apenas `diagnostics.log`).

---

## 2. Verificação de saúde

Comando Tauri: `diagnostics_health` (`run_health_check_at` em `src-tauri/src/diagnostics.rs`).
Cada item devolve fato, hipótese opcional, duração e, quando houver, `repairId`/`repairLabel`.

| id do check | O que verifica | Grupo |
|---|---|---|
| `storage-dir` | Pasta de dados existe e aceita escrita (teste real de escrita e tamanho) | environment |
| `settings-file` | `settings.json` existe e é válido | configuration |
| `appearance-file` | `appearance.json` existe e é válido | configuration |
| `manifests` | Manifestos de aplicativos carregam sem avisos | connectivity |
| `diagnostics-log` | Registro ativado e pasta/arquivo de log | diagnostics |
| `port-8765` | Porta TCP 8765 em escuta e PID (somente o Windows usa `netstat`) | environment |
| `zentra-processes` | Processos com “zentra” no nome (instâncias duplicadas) | environment |
| `connected-clients` | Aplicativos compatíveis detectados | connectivity |
| `opencode-auth` | Autenticação local do OpenCode quando detectado | connectivity |

A verificação usa `tasklist` e `netstat` no Windows, sem janela visível, e não altera dados.
Resultados são classificados em `ok`, `warn`, `error` e `info`.

---

## 3. Reparos disponíveis

Comando Tauri: `diagnostics_repair(issueId)` (`repair_issue_at` em `src-tauri/src/diagnostics.rs`).
A UI só mostra botão de reparo quando o check devolve `repairId` e `repairLabel`.

| id | Nome na UI | O que faz | O que altera | Backup antes? | Teste unitário |
|---|---|---|---|---|---|
| `create-data-dir` | Criar pasta de dados | Cria a pasta de dados quando `storage-dir` está ausente | Cria a pasta raiz de dados | Não se aplica | **Sim** — `repair_creates_missing_data_dir` |
| `reset-settings` | Salvar cópia do arquivo inválido e restaurar padrões | Renomeia `settings.json` inválido para `settings.invalid-<carimbo>.json` e grava `GeneralSettings::default()` | Cria/renomeia arquivos em `<pasta de dados>` | Sim: preserva o arquivo inválido por rename | **Sim** — `repair_resets_invalid_settings_and_preserves_the_file` |
| `reset-appearance` | Salvar cópia do arquivo inválido e restaurar perfil padrão | Renomeia `appearance.json` inválido para `appearance.invalid-<carimbo>.json` e grava `AppearanceSettings::default()`; se o arquivo não existir, recria o padrão | Cria/renomeia arquivos em `<pasta de dados>` | Sim: preserva o arquivo inválido por rename | **Sim** — `repair_recreates_missing_appearance_with_defaults` |
| `create-logs-dir` | Criar pasta de logs | Cria `<pasta de dados>/logs/` quando o log está ativado e a pasta não existe | Cria pasta `logs/` | Não se aplica | **Sim** — `repair_creates_missing_logs_dir` |

Observações:

- `issue_id` desconhecido devolve erro: "Nenhum reparo automático foi identificado para ... Nenhum dado foi alterado."
- Os reparos de reset não fazem rollback automático se a gravação dos padrões falhar; o arquivo inválido já foi preservado com outro nome e pode ser recuperado manualmente.
- Causas sem reparo seguro (pasta somente leitura, porta 8765 ocupada, processos ZENTRA múltiplos, avisos de manifestos, autenticação de aplicativos) são apenas informadas.
- O card **Controle do Core** é somente informativo: não existem botões de iniciar, parar ou reiniciar porque o Core ainda não tem processo próprio.

---

## 4. Exportação do relatório

Comando Tauri: `diagnostics_export` (`export_diagnostics_at` em `src-tauri/src/diagnostics.rs`).

- Gera um JSON local em `<pasta de dados>/exports/zentra-diagnostics-<AAAAMMDD-HHMMSS>.json`.
- Formato `zentra-diagnostics-report` v1, com `transmission = "manual"`, versão do app, plataforma, `dataRoot`, resumo das configurações não sensíveis (idioma, dicas, comportamento ao fechar, diagnóstico, tema e cor de destaque), resultado da verificação de saúde e até 200 eventos recentes do log.
- Não há envio automático nem telemetria. O envio é decisão do usuário.
- O relatório inclui o caminho absoluto da pasta de dados (`dataRoot`); revise antes de compartilhar.

---

## 5. Comandos Tauri registrados

Em `src-tauri/src/lib.rs`:

- `diagnostics_read` — lê o log.
- `diagnostics_clear` — limpa o log.
- `diagnostics_health` — executa a verificação de saúde.
- `diagnostics_repair` — aplica um reparo pelo `issueId`.
- `diagnostics_export` — exporta o relatório local.

## 6. Testes automatizados relevantes

Em `src-tauri/src/diagnostics.rs` (`cargo test`):

- `logging_is_off_by_default`
- `logging_records_structured_entries_and_respects_level`
- `repair_resets_invalid_settings_and_preserves_the_file`
- `repair_creates_missing_data_dir`
- `repair_recreates_missing_appearance_with_defaults`
- `repair_creates_missing_logs_dir`
- `export_writes_local_report_without_network`
