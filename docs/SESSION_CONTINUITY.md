# ZENTRA 2.1.0.0 — Session Continuity

**Subsistema:** C  
**Data:** 2026-12-26  
**Estado:** especificação consolidada; **nenhuma implementação ainda** (etapa 5 da ordem incremental)

---

## 1. Responsabilidade

Observar, registrar, armazenar e transferir o histórico de trabalho dos clientes conectados,
independente de provedor e de aplicativo. Também é a base para o monitoramento externo de conversas
que já acontecem fora do ZENTRA.

## 2. Monitoramento externo de conversas

O ZENTRA deve acompanhar conversas externas nos aplicativos conectados sem exigir que elas comecem
dentro dele. Só aplicativos escolhidos pelo usuário são monitorados, com permissão individual.

### Dados previstos por mensagem

- Identificador do aplicativo e da sessão (originais quando o aplicativo fornecer; caso contrário,
  ID interno do ZENTRA, sem inventar IDs externos).
- ID de cada mensagem e da resposta externa, quando disponível; link/referência da conversa.
- Horário, papel (usuário, assistente, ferramenta, sistema visível), conteúdo **visível**.
- Provedor e modelo, chamadas de ferramenta, resultados de ferramentas, erros e estado da execução.

### Regras

- Preservar a ordem original das mensagens.
- Capturar atualizações de streaming quando o mecanismo oficial permitir.
- Deduplicar por ID original (ou por chave interna estável quando não houver ID).
- Não capturar prompt de sistema privado, credenciais nem raciocínio interno não disponibilizado ao
  usuário. (No OpenCode, as partes do tipo `reasoning` existem no banco, mas não fazem parte do
  conteúdo visível e não devem ser registradas.)
- Quando o aplicativo não oferecer observação em tempo real, o ZENTRA deve dizer isso; exportação ou
  leitura histórica não são prova de monitoramento ao vivo.

## 3. Pacote de continuidade

Pacote independente do cliente original, com:

- Identificação da sessão original (IDs externos preservados como referência) e ID interno próprio.
- Histórico visível relevante e a solicitação original.
- Última resposta concluída e última resposta interrompida, marcada como incompleta.
- Ferramentas executadas, resultados, arquivos e referências.
- Provedor e modelo anteriores, estado do trabalho e próxima ação sugerida.

### Regras de transferência

- Se o aplicativo original oferecer mecanismo oficial para continuar ou trocar de modelo, o ZENTRA
  pode solicitá-lo. Caso contrário, cria uma **nova sessão** no próximo provedor e entrega o pacote.
- O ZENTRA nunca afirma que a sessão externa foi continuada quando na verdade uma nova conversa foi
  criada; a interface distingue “continuada no aplicativo original” de “continuada em nova sessão”.
- Operações já executadas não são repetidas automaticamente.

## 4. Observações do ambiente real (2026-12-19)

Levantamento somente leitura, sem alterar dados dos aplicativos:

- **OpenCode Desktop 2.5.1:** banco SQLite `%USERPROFILE%\.local\share\opencode\opencode.db` com 19
  sessões (`session_v2`), 10.286 mensagens (`session_message`, tipos `user`, `assistant`, `system`,
  `synthetic`, `idle`, `model-switched`, `compaction`) e 20.424 partes (`session_part`, tipos `text`,
  `tool`, `reasoning`). A API local oferece sessões, mensagens, contexto, troca de modelo, envio de
  prompt, exportação/importação de sessão e log de eventos por sessão.
- **Goose 1.63.0:** banco SQLite `%APPDATA%\Block\goose\data\sessions\sessions.db` com 3 sessões e
  1.480 mensagens (`role`, `content_json`, timestamps, tokens, metadados). A documentação oficial
  também descreve o servidor ACP `goose serve` e exportação JSON/Markdown.

Esses dados apoiam a implementação futura; **o ZENTRA ainda não os lê nem os monitora**.

## 5. Caminho de implementação

1. Modelo interno de sessão, mensagem e evento com regras de deduplicação.
2. Adaptador OpenCode: leitura de sessões e acompanhamento de novos eventos pela API/plugin oficial.
3. Adaptador Goose: leitura de `sessions.db` (somente leitura) e avaliação do `goose serve`.
4. Pacote de continuidade e fluxo “continuar em outro provedor”.
5. Persistência local criptografada/opt-in e controles de permissão por aplicativo.
