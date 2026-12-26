# ZENTRA 2.1.0.0 — Universal Provider Connectivity

**Subsistema:** B  
**Data:** 2026-12-26  
**Estado:** especificação consolidada; **nenhum adaptador implementado ainda** (etapa 6 da ordem incremental)

---

## 1. Responsabilidade

Comunicar-se com serviços e APIs de IA sem limitar tudo ao protocolo OpenAI Chat Completions. Cada
provedor usa um adaptador próprio que preserva as particularidades de sua API e informa limitações
em vez de converter recursos silenciosamente.

Este subsistema é independente do Universal Client Connectivity (aplicativos instalados) e do
Session Continuity (histórico de trabalho). Um cliente pode usar qualquer provedor; uma sessão pode
migrar entre clientes e provedores.

## 2. Adaptadores planejados

| Adaptador | Protocolo | Particularidades que devem ser preservadas | Estado |
|---|---|---|---|
| OpenAI Chat Completions | `POST /v1/chat/completions` | Mensagens por papel, `tools`, `tool_calls`, streaming SSE, `response_format`, parâmetros específicos do modelo | Planejado |
| OpenAI Responses API | `POST /v1/responses` | Itens de entrada/saída, `previous_response_id`, ferramentas nativas, streaming de eventos | Planejado |
| Anthropic Messages API | `POST /v1/messages` | Blocos de conteúdo, `system` separado, `tool_use`/`tool_result`, `stop_reason`, streaming por eventos, limites próprios | Planejado |
| Google Generative AI | `generateContent` / `streamGenerateContent` | `contents`/`parts`, `systemInstruction`, function calling, `safetySettings`, `usageMetadata` | Planejado |
| Outros | Conforme especificação oficial | Avaliados um a um | A avaliar |

A lista de provedores do painel “Provedores” do protótipo continua **fictícia e demonstrativa**.
Ela não representa nenhum adaptador real.

## 3. Regras de projeto

1. **Sem normalização destrutiva.** Um recurso sem equivalente no adaptador de destino não é
   descartado em silêncio: o resultado informa a limitação.
2. **Capacidades explícitas.** Cada adaptador declara o que suporta (streaming, ferramentas, visão,
   raciocínio, cache, etc.) e o roteador só escolhe destinos compatíveis com o pedido.
3. **Preservar identificadores.** IDs de resposta, chamadas de ferramenta e eventos originais são
   mantidos como referências externas; o ZENTRA gera IDs internos próprios.
4. **Erros fiéis.** Códigos HTTP, tipo de erro e mensagem do provedor são preservados; não há
   mascaramento como sucesso.
5. **Credenciais.** Chaves ficam fora do frontend e nunca são exibidas em logs ou na interface.
6. **Sem conexão não solicitada.** Nenhuma chamada de rede ocorre sem uma ação explícita de
   configuração ou teste.

## 4. Relação com Session Continuity

O Session Continuity entrega um pacote independente de provedor (solicitação original, histórico
visível, última resposta concluída ou interrompida, ferramentas e resultados, arquivos e referências,
provedor/modelo anteriores, próxima ação sugerida). O adaptador de provedor só traduz esse pacote
para o formato do destino e informa o que não pôde ser preservado.

## 5. Caminho de implementação

1. Contratos internos de requisição/resposta com capacidades.
2. Adaptador OpenAI Chat Completions (primeiro, por ser o mais comum).
3. Adaptadores OpenAI Responses, Anthropic Messages e Google Generative AI, cada um testado contra
   a especificação oficial.
4. Interface de provedores real, substituindo gradualmente a tabela fictícia do protótipo.

Nada disso está implementado nesta entrega.
