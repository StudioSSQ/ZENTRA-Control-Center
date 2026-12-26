# ZENTRA 2.1.0.0 — Integration Matrix

**Data:** 2026-12-26  
**Legenda de estado no ZENTRA:** Implementado e verificado • Implementado sem verificação • Planejado • Não implementado

---

## 1. Matriz por aplicativo

| Aplicativo | Detecção | Versão | Verificação de conexão | Ler sessões | Eventos em tempo real | Enviar mensagem | Trocar modelo | Exportar histórico | Restaurar sessão | ACP |
|---|---|---|---|---|---|---|---|---|---|---|
| OpenCode | Implementado e verificado (2.5.1) | Implementado e verificado (caminho + banco) | Implementado e verificado (API local HTTP + Basic auth, HTTP 200) | Não implementado | Não implementado | Não implementado | Não implementado | Não implementado | Não implementado | Não avaliado |
| Goose | Implementado e verificado (1.63.0) | Implementado e verificado (`goose --version`) | Não implementado | Não implementado | Não implementado | Não implementado | Não implementado | Não implementado | Não implementado | Não avaliado |

### O que o aplicativo oferece (segundo documentação oficial e inspeção local)

| Aplicativo | Mecanismos oficiais identificados | O que o ZENTRA pode capturar no futuro | Limitações em aberto |
|---|---|---|---|
| OpenCode 2.5.1 | API de servidor local (autenticada), SDK de cliente, plugin no servidor, banco SQLite, integração ACP | Sessões, mensagens visíveis, partes de texto e ferramentas, metadados de modelo/provedor, eventos de sessão | Plugin oficial do ZENTRA ainda não existe; stream/eventos não implementados; `reasoning` não deve ser capturado |
| Goose 1.63.0 | `goose serve` (ACP), banco SQLite `sessions.db`, exportação JSON/Markdown | Sessões, mensagens, chamadas/resultados de ferramentas, tokens e provedor/modelo registrados | Observação em tempo real não validada; exportação não é monitoramento ao vivo |

## 2. Matriz por subsistema

| Subsistema | Documento | Estado nesta entrega |
|---|---|---|
| A. Universal Client Connectivity | `docs/CLIENT_CONNECTIVITY.md` | Registro de manifestos versionados, descoberta real no Windows, escada de estados, UI “Aplicativos conectados”, verificação OpenCode |
| B. Universal Provider Connectivity | `docs/PROVIDER_PROTOCOLS.md` | Especificado; nenhum adaptador implementado; tabela de provedores segue demonstrativa |
| C. Session Continuity | `docs/SESSION_CONTINUITY.md` | Especificado; nenhuma leitura/gravação/transferência implementada |

## 3. Matriz de protocolos de provedor

| Protocolo | Adaptador | Estado |
|---|---|---|
| OpenAI Chat Completions | — | Planejado |
| OpenAI Responses API | — | Planejado |
| Anthropic Messages API | — | Planejado |
| Google Generative AI | — | Planejado |
| OpenAI-compatible via endpoint local (`ZENTRA Core`) | — | Protótipo apenas demonstrativo (sem roteador) |

## 4. Detecção real observada nesta máquina (2026-12-19)

| Item | OpenCode | Goose |
|---|---|---|
| Instalação | `%APPDATA%\ai.opencode.desktop\cli\2.5.1-x64\opencode-cli.exe` | `%LOCALAPPDATA%\Programs\Goose\Goose.exe` (+ `resources\bin\goose.exe`) |
| Processo no momento da varredura | `opencode-cli.exe` PID 6692 (`serve --service`) | Não estava em execução |
| Porta local | `127.0.0.1:28894` | — |
| Configuração | `%USERPROFILE%\.config\opencode\opencode.json`, `service.json` | `%APPDATA%\Block\goose\config\config.yaml` |
| Dados | `%USERPROFILE%\.local\share\opencode\opencode.db` (19 sessões, 10.286 mensagens) | `%APPDATA%\Block\goose\data\sessions\sessions.db` (3 sessões, 1.480 mensagens) |
| Verificação de conexão pelo ZENTRA | Sucesso (HTTP 200; 1 sessão listada na consulta de teste; nenhum conteúdo lido) | Não implementada |

## 5. Regra de honestidade

Uma linha só pode dizer “Implementado e verificado” quando houver verificação correspondente
executada na máquina. Configuração existente, detecção de instalação ou exportação de histórico não
provam conexão, observação em tempo real nem continuidade de sessão.
