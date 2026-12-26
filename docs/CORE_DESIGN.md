# Desenho do Core — ZENTRA 2.0

**Projeto:** ZENTRA 2.0 (Rust/Tauri 2 + React/TypeScript)  
**Status:** apenas desenho de documentação. Não há implementação.  
**Origem das decisões:** decisões de negócio registradas internamente.
**Sanitização:** caminhos relativos ao repositório; sem nomes de usuário, credenciais, tokens ou chaves.

---

## 2.1. Propósito e escopo

O Core é o componente nativo do ZENTRA 2.0 que, quando existir, atua como proxy transparente local entre aplicativos clientes (OpenCode, Goose e futuros) e provedores de IA (locais ou remotos).

O que o Core **é**:
- um listener local em porta(s) configurável(is);
- um roteador que identifica cada cliente por (porta + auth) e encaminha para o provedor/destino correto;
- um registro de eventos de fallback e de saúde.

O que o Core **não é** (nesta fase e, salvo decisão contrária, nunca no 2.0 aberto):
- não é implementação nesta fase — este documento é só desenho;
- não é checagem de licença, telemetria, ping ou chamada de casa: o 2.0 aberto nunca tem isso;
- não é manipulação de PID — a identidade do cliente é (porta + auth), nunca PID;
- não é serviço de nuvem — não chama casa;
- não é o relay de pareamento entre máquinas.

Decisões de negócio que este desenho respeita: "sem telemetria" é promessa do 2.0 aberto; funcionalidades adicionais e validação de licença são de responsabilidade de edições separadas, não do binário aberto.

---

## 2.2. Visão geral da arquitetura

Diagrama textual (fluxo de dados):

```
Cliente A (OpenCode, porta P1, auth A1) \
                                        + Core (listener + auth + router + adaptador de provedor + log de eventos + config)
Cliente B (Goose, porta P2, auth B2)   /                                                 |
Cliente C (futuro, porta P3, auth C3) /                                                  v
                                                                              Provedor 1 (local ou remoto)
                                                                              Provedor 2 (local ou remoto)
                                                                              Provedor N (local ou remoto)
```

Componentes do Core (conceituais):
- **Listener**: escuta em porta(s) local(is) configurável(is).
- **Auth**: identifica o cliente que se conectou por (porta + auth).
- **Router**: escolhe o provedor/destino com base na regra do cliente e na ordem configurável de provedores.
- **Adaptador de provedor**: traduz a requisição do cliente para o protocolo do provedor de destino.
- **Log de eventos**: registra eventos de fallback e de saúde (sem segredos, sem conteúdo de conversa).
- **Config**: leitura/gravação de `settings.json` (porta, auth por cliente, ordem de provedores, fallback, endpoint).

O Core é acionado pelo app ZENTRA (Tauri) quando o usuário habilita; não sobe sozinho como serviço independente sem ação do usuário.

---

## 2.3. Modelo de identidade

**[VERIFICADO]** A identidade do cliente é **(porta + auth)**, NÃO PID.

O termo "PID mascarado" usado em discussões anteriores é um reframing do problema real de porta/roteamento: não se manipula PID de processo para identificar cliente. Manipulação de processo não se faz neste desenho.

Dois modos de identidade (o desenho deve suportar pelo menos um; avaliar os dois no desenho detalhado):

- **(a) Porta única compartilhada + auth distinguindo o cliente**: um único listener; cada cliente se autentica de forma distinta (ex.: token/cabeçalho por cliente) para que o router saiba quem está chamando.
- **(b) Porta alocada por cliente**: cada cliente usa uma porta diferente; apps que não suportam auth customizada podem ser identificados pela porta de entrada.

O Core deve aceitar configuração que selecione qual modo usar, e deve ser possível operar com um ou com o outro (ou ambos em paralelo).

---

## 2.4. Roteamento

Como o Core escolhe o provedor/destino:
- Regra por cliente: cada cliente (identificado por porta + auth) está associado a um provedor de destino ou a uma cadeia de provedores.
- Ordem configurável de provedores: cada provedor pode ser habilitado/desabilitado e ter prioridade; a ordem define quem é tentado primeiro.
- Endpoint de roteamento configurável desde o desenho: local (mesma máquina) ou remoto (outro endereço). Isso permite que o relay futuro do Pro não exija reescrever o Core — basta apontar o endpoint para o relay.

O roteador é stateless quanto ao conteúdo: não lê nem armazena conteúdo de conversa; apenas encaminha requisições HTTP.

---

## 2.5. Fallback de provedor

**[VERIFICADO]** Requisito de fallback registrado internamente; este desenho o traduz em comportamento do Core.

Quando um provedor está bloqueado (conteúdo, quota, 4xx, 429 ou outro erro de transporte):
1. Registrar evento com: provedor, modelo, tipo de bloqueio e timestamp.
2. Tentar o próximo provedor habilitado na ordem configurada.
3. Nunca esconder o evento do usuário.
4. Expor a sequência de tentativas na Atividade (quando a Atividade for real no app).
5. Configurável por provedor: habilitar/desabilitar fallback e ordem.

O evento de fallback segue o formato estruturado já existente em `diagnostics.rs` (`LogEntry`: timestamp, level, component, category, operation, result, error_code, cause, fallback, attempts, detail, etc.) — sem gravar credenciais, tokens, cabeçalhos de autorização ou conteúdo de conversa.

---

## 2.6. Multi-dispositivo

O Core local na máquina A pode escutar em interface não-local (LAN, Tailscale, VPN) para atender clientes de outras máquinas na mesma rede privada.

Alternativamente (ou complementarmente), o pareamento entre máquinas em redes diferentes (exemplo de caso de uso: "SP ↔ Acre") é feito via relay — serviço futuro de edição separada, não parte do Core.

**[HIPÓTESE]** Tunelamento é requisito fora do Core: o Core não implementa túnel próprio; o relay futuro do Pro é o que dispensa túnel manual.

---

## 2.7. Contrato mínimo do adaptador de provedor

Pseudo-interface em texto (NÃO é código real; não inventar campo que o config atual não suporte). Baseado no que `settings.rs` (provedores, roteamento) já descreve.

Um provedor, conceitualmente, precisa expor:

```
Provedor:
  - id (identificador interno, ex.: groq, nvidia, cloudflare, openrouter, kilo, fortytwo)
  - nome para exibição
  - habilitado (true/false)
  - prioridade/ordem na cadeia
  - endpoint base (URL)
  - autenticação (por cliente, não armazenar senha em claro no log)

Operações conceituais:
  - listar modelos disponíveis
  - chat/completions (requisição do cliente -> resposta do provedor)
  - streaming (SSE ou equivalente, opcional por provedor)
  - tool calls (opcional por provedor)
  - health (verificar se o provedor responde)
  - erro estruturado (código + tipo: conteúdo, quota, 4xx, 429, transporte)
```

O adaptador de provedor do Core encapsula cada provedor atrás desse contrato, de modo que o router não dependa do protocolo específico de cada um.

---

## 2.8. Segurança e privacidade

- Nenhum segredo (apiKey, token, senha, cabeçalho de autorização) é gravado em log.
- Auth por cliente: o Core armazena apenas o necessário para identificar o cliente (porta + auth); não armazena senha de provedor em claro em log.
- "Sem telemetria" do 2.0 aberto: o Core não envia dados de uso, não faz ping, não chama casa.
- O Core não inicia conexões de saída por iniciativa própria; só encaminha requisições que o cliente fez.
- Licença/checagem de assinatura: responsabilidade de edições separadas, não do 2.0 aberto.

---

## 2.9. Configuração e persistência

O que vai para `settings.json` (na pasta de dados do ZENTRA, resolvida por `settings.rs` via `ZENTRA_DATA_DIR` ou `%APPDATA%`):

```
core:
  listening_port(s): porta(s) local(is) do Core
  identity_mode: "shared_port_with_auth" | "port_per_client" | "both"
  clients: [
    { id, auth_identifier, provider_order: [provider_id, ...], fallback_enabled: true/false }
  ]
  providers: [
    { id, enabled: true/false, priority, endpoint: "local|remote", base_url }
  ]
  fallback:
    enabled: true/false
    log_events: true/false
    expose_in_activity: true/false
  routing_endpoint: "local" | "remote" (URL configurável)
```

Onde mora: na pasta de dados do ZENTRA (`settings.json`), seguindo o padrão existente em `settings.rs` (`data_dir()`, `settings_file(root)`), com leitura/gravação atômica e fallback para valores padrão quando o arquivo estiver ausente ou inválido.

---

## 2.10. Pontos em aberto (decisões que o desenho NÃO fecha)

Estes são pontos de decisão para o usuário/equipe, não para o agente inventar:

- Porta padrão do Core (qual porta escutar? 8765 é usada pelo roteador 1.0.1.10 — evitar conflito?).
- Quem gera o token/identificador de auth por cliente e como é rotacionado.
- Quantos clientes simultâneos o Core deve suportar.
- Ordem de fallback: global para todos os clientes, por cliente ou dinâmica (baseada em saúde do provedor).
- Quem expõe a Atividade: o Core emite eventos e o ZENTRA (frontend) consome e exibe? Ou o Core expõe uma API de leitura de eventos?
- Autenticação do relay entre máquinas (quando o relay do Pro existir): qual mecanismo?
- Como o Core se descobre: registry local, config estática ou variável de ambiente (`ZENTRA_*`)?
- Suporte a IPv6 e a interfaces não-local (LAN/Tailscale/VPN): quais interfaces escutar por padrão?

---

## 2.11. O que fica FORA desta fase

- Implementação do Core (briefing: só inicia após a base deste desenho ser validada).
- Relay de pareamento entre máquinas (serviço futuro de edição separada).
- Funcionalidades adicionais e validação de licença (edições separadas).
- Validação de licença no 2.0 aberto (expressamente excluída desta fase).
- Instalador/pacote (MSI/NSIS).
- Migração de dados do ZENTRA 1.x.

---

## 2.12. Critérios de aceite para "Core v1" (quando implementado)

Checklist do que precisa estar verdadeiro antes de considerar o Core v1 pronto (sem implementar agora):

- [ ] O Core escuta em porta(s) local(is) configurável(is) e aceita conexões de múltiplos clientes.
- [ ] Cada cliente é identificado por (porta + auth); nenhuma identificação por PID.
- [ ] O router encaminha para o provedor/destino correto com base na regra do cliente e na ordem configurável.
- [ ] O endpoint de roteamento é configurável (local ou remoto) sem reescrever o Core.
- [ ] Em bloqueio de provedor, o evento é registrado (provedor, modelo, tipo, timestamp) e o próximo provedor habilitado é tentado.
- [ ] Nenhum segredo/credencial aparece em log.
- [ ] "Sem telemetria": o Core não faz chamada de casa nem envia dados de uso.
- [ ] O comportamento de fallback é configurável por provedor (habilitar/desabilitar, ordem).
- [ ] A sequência de fallback pode ser exposta na Atividade do ZENTRA (quando a Atividade for real).
- [ ] Configuração persiste em `settings.json` com fallback para valores padrão e leitura atômica.

---

## Fim do desenho

Este documento é apenas desenho. Nenhum código foi escrito nem será escrito a partir dele nesta fase. Para implementar, validar primeiro estes critérios de aceite com a equipe/usuário.
