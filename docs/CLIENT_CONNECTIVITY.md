# ZENTRA 2.1.1.0 — Universal Client Connectivity

**Subsistema:** A + descoberta para C (Session Continuity)  
**Código:** `src-tauri/src/connectivity.rs`, `src-tauri/manifests/*.client.json`, `src/components/ConnectedApps.tsx`  
**Data:** 2026-12-26  
**Etapa:** 1 — arquitetura universal consolidada; adaptador OpenCode em detecção + verificação de API

---

## 1. Responsabilidade

O Universal Client Connectivity descobre, identifica e administra aplicativos de IA instalados no
computador. Ele não é exclusivo de nenhum aplicativo: o Core não contém nomes de clientes; toda
detecção vem de **manifestos versionados**.

O subsistema é separado de:

- **Universal Provider Connectivity** (`docs/PROVIDER_PROTOCOLS.md`) — APIs de provedores de IA.
- **Session Continuity** (`docs/SESSION_CONTINUITY.md`) — observação, registro e transferência de
  histórico de trabalho, independente de cliente e provedor.

## 2. Registro de manifestos

Cada cliente é descrito por um arquivo JSON `*.client.json` com `manifestVersion: 1`:

| Campo | Conteúdo |
|---|---|
| `id`, `displayName`, `publisher` | Identificação do cliente |
| `supportedOs` | Sistemas operacionais suportados |
| `detection.installGlobs` | Caminhos de executável; aceita `*` por componente e variáveis `{APPDATA}`, `{LOCALAPPDATA}`, `{USERPROFILE}`, entre outras |
| `detection.processNames` | Nomes de processo (sem `.exe`) |
| `detection.configGlobs` / `dataGlobs` | Arquivos de configuração e de dados/histórico |
| `detection.registryNames` | Nomes exibidos no registro de desinstalação do Windows |
| `detection.versionCommand` / `versionFromPath` | Como obter a versão (comando do cliente ou componente do caminho) |
| `authMethods` | Métodos de autenticação conhecidos |
| `connectionMethods[]` | Mecanismos de conexão, transporte, prioridade e **status real** (`verificado`, `planejado`, `disponivel-nao-implementado`, `disponivel-nao-validado`, `nao-avaliado`) |
| `configFormats` | Formatos de configuração |
| `capabilities` | O que o **aplicativo** oferece: ler sessões, eventos em tempo real, enviar mensagens, trocar modelo, exportar histórico, restaurar sessões |
| `limitations` | Limitações conhecidas e o que o ZENTRA ainda não faz |
| `docs` | Documentação oficial consultada |
| `adapter.probe` | Qual adaptador de verificação o Rust usa (`opencode-http-basic` ou `none`) |

**Extensão sem recompilar:** além dos manifestos embutidos no binário, o registro lê arquivos
`*.json` do diretório `%APPDATA%\zentra-control-center\manifests` (ou da variável
`ZENTRA_MANIFESTS_DIR`). Um manifesto externo com o mesmo `id` substitui o embutido; um `id` novo
adiciona um cliente. Manifestos inválidos são ignorados e geram aviso na interface.

**Limite atual:** um cliente novo só tem detecção automática. Verificação de conexão, leitura de
sessões e monitoramento dependem de um adaptador no Rust (`adapter.probe`). Sem adaptador, a
interface informa que a verificação ainda não foi implementada.

## 3. Detecção universal (Windows)

Métodos executados pela camada Rust (sem PowerShell):

1. Caminhos de instalação, configuração e dados, com expansão de variáveis de ambiente e curinga.
2. Processos em execução (`tasklist /FO CSV /NH`).
3. Portas TCP locais em escuta dos processos encontrados (`netstat -ano -p TCP`).
4. Registro de instalação do Windows (`reg query` em HKLM, WOW6432Node e HKCU, chave Uninstall).

Nada de rede externa é usado na detecção. Nenhum conteúdo de configuração ou sessão é lido nesta etapa.

### Escada de estados

O ZENTRA só mostra um estado quando a verificação correspondente ocorreu:

| Estado | Critério |
|---|---|
| Detectado | Executável, processo, registro ou dados localizados |
| Identificado | Versão obtida (caminho, comando `--version` ou registro) |
| Compatível | Manifesto declara ao menos um mecanismo de conexão |
| Configurado | Arquivo de configuração local localizado |
| Conectado | Só após `Verificar conexão` retornar sucesso real |
| Histórico acessível | Ainda não implementado (etapa 3) |
| Monitoramento ativo / Sincronizado / Operacional | Ainda não implementado |

## 4. Adaptadores implementados nesta etapa

### OpenCode (adaptador de primeira classe — etapa 2 em andamento)

- **Detecção:** executável em `%APPDATA%\ai.opencode.desktop\cli\<versão>\opencode-cli.exe` (e
  caminhos alternativos no manifesto), processo `opencode-cli`, configuração em
  `%USERPROFILE%\.config\opencode` (`opencode.json`, `service.json`), dados em
  `%USERPROFILE%\.local\share\opencode\opencode.db`.
- **Versão:** lida do componente de versão do caminho de instalação e confirmada no banco (`session_v2.version`).
- **Verificação de conexão (real, implementada):**
  1. Confirma processo em execução e porta TCP local em escuta.
  2. Lê a senha local de `service.json` **somente em memória**.
  3. Faz `GET /api/session?limit=1&order=desc` em `127.0.0.1:<porta>` com `Authorization: Basic`
     (usuário `opencode` + senha), conforme API v2 oficial.
  4. Sucesso = HTTP 200 com lista de sessões reconhecida. Nenhum conteúdo de sessão é lido ou exibido.
- **O que ainda não existe:** listar sessões, acompanhar eventos em tempo real (`/api/...` stream/SSE),
  ler mensagens, trocar modelo, enviar mensagens, plugin oficial do ZENTRA, integração ACP.

### Goose (detecção apenas — etapa 4 futura)

- **Detecção:** `%LOCALAPPDATA%\Programs\Goose\Goose.exe`, processo `Goose`, configuração em
  `%APPDATA%\Block\goose\config\config.yaml`, dados em
  `%APPDATA%\Block\goose\data\sessions\sessions.db`.
- **Versão:** comando `resources\bin\goose.exe --version` (com limite de tempo de 3 s).
- **Verificação de conexão:** não implementada. A interface informa a limitação e não apresenta o
  Goose como conectado.
- **Mecanismos candidatos (documentados no manifesto):** `goose serve` (ACP), banco SQLite
  `sessions.db` em leitura e exportação oficial JSON/Markdown. Nenhum foi validado pelo ZENTRA ainda.

## 5. Interface

A área **Integrações → Aplicativos conectados** (seção “Aplicativos” na sidebar) mostra, para cada
cliente do registro:

- Estado (Detectado / Não detectado), versão e fonte da versão.
- Caminho de instalação, processo/PID, porta local, configuração e dados.
- Etapas de integração concluídas.
- Capacidades declaradas pelo aplicativo (não confundir com o que o ZENTRA já implementa).
- Mecanismos declarados com o status real de validação.
- Limitações conhecidas.
- Botão **Verificar conexão** apenas quando existe adaptador; o resultado é exibido com data/hora.

A área é somente leitura: não configura, não altera arquivos dos clientes e não envia dados.

## 6. Testado e não testado

**Testado (2026-12-19, nesta máquina):**

- Detecção real de OpenCode Desktop 2.5.1 e Goose 1.63.0.
- Leitura autenticada da API local do OpenCode (HTTP 200, 1 sessão recente listada na consulta de teste).
- `opencode.db` contém 19 sessões (`session_v2`), 10.286 mensagens (`session_message`) e 20.424 partes (`session_part`).
- `sessions.db` do Goose contém 1.480 mensagens em 3 sessões.
- Testes unitários Rust do registro, expansão de variáveis, curinga, versão por caminho, Base64 e escada de estados.

**Não testado:**

- Leitura/acompanhamento de sessões em tempo real pelos adaptadores do ZENTRA (não implementado).
- Troca de modelo e envio de continuação via OpenCode ou Goose (não implementado).
- macOS e Linux (o código de descoberta usa ferramentas do Windows; outras plataformas retornam
  listas vazias de processos/portas/registro).
- Instalação em caminhos diferentes dos observados.
