# Backup e restauração — ZENTRA 2.0

Documento técnico do formato `.zentra-backup`, do backup seletivo e da restauração.
Caminhos relativos à raiz do repositório e à pasta de dados do usuário
(`%APPDATA%\zentra-control-center` ou `ZENTRA_DATA_DIR`). Nenhum valor secreto é transcrito aqui.

---

## 1. Onde os dados e backups ficam

| Item | Local | Fonte |
|---|---|---|
| Pasta de dados | `ZENTRA_DATA_DIR` → preview de onboarding → `ZENTRA_APP_CONFIG_DIR` ou `%APPDATA%\zentra-control-center`, com ponteiro opcional `data-location.txt` | `src-tauri/src/settings.rs` |
| Backups `.zentra-backup` | `<pasta de dados>/backups/` | `settings.rs` (`backups_dir`) |
| Logs de diagnóstico | `<pasta de dados>/logs/diagnostics.log` | `diagnostics.rs` |
| Relatórios exportados | `<pasta de dados>/exports/` | `settings.rs` |
| Manifestos de aplicativos | `<pasta de dados>/manifests/` | `settings.rs` |

Categorias do backup seletivo (`src-tauri/src/backup.rs`):

| id | Conteúdo incluído | Situação |
|---|---|---|
| `preferences` | `settings.json` | Persistido |
| `visualProfiles` | `appearance.json` | Persistido |
| `connectedApps` | `manifests/` (arquivos relativos) | Persistido se houver manifestos |
| `logs` | `logs/diagnostics.log` | Persistido quando o log está ativado |
| `providers` | `providers.json` | Ainda não persistido pelo Core; incluído se o arquivo existir |
| `routingChains` | `routing.json` | Ainda não persistido |
| `sessionHistory` | `sessions/` | Ainda não produzido |

A rotação do log cria `logs/diagnostics.1.log`; apenas `logs/diagnostics.log` entra no backup.
`settings.json` e `appearance.json` guardam preferências e tema, não credenciais.

---

## 2. Formato v2 (atual, protegido por DPAPI)

Arquivo JSON UTF-8. Estrutura:

```json
{
  "format": "zentra-backup",
  "version": 2,
  "encryption": { "method": "dpapi" },
  "createdAt": "2026-12-22T20:00:00Z",
  "createdAtMs": 1797969600000,
  "appVersion": "2.1.0.0-teste.1",
  "containsCredentials": false,
  "manifest": {
    "files": [{ "path": "settings.json", "size": 333 }],
    "count": 1
  },
  "payload_b64": "<Base64 do payload cifrado por DPAPI>",
  "headerHash": "<SHA-256 hexadecimal>"
}
```

- `payload_b64`: JSON interno `{ categories, payload }` (payload = categorias → arquivos → Base64) cifrado com **DPAPI** (`CryptProtectData`, escopo da conta Windows atual, `CRYPTPROTECT_UI_FORBIDDEN`). O Base64 é só transporte do bloco cifrado.
- `manifest`: apenas caminhos relativos e tamanhos em bytes. **Não** guarda hash do conteúdo em claro.
- `containsCredentials`: calculado na criação. Fica `true` quando `providers.json` está no backup e tem campo não vazio de credencial (`apiKey`, `api_key`, `api-key`, `token`, `secret`, `password`, `senha`, em qualquer nível do JSON); caso contrário `false`.
- `headerHash`: SHA-256 do JSON canônico `{ version, encryption, containsCredentials, createdAtMs, payloadSha256 }`, onde `payloadSha256 = SHA-256(payload_b64)`. Protege os metadados contra alteração.
- Crate usado: `windows` 0.62 (`Win32_Security_Cryptography` e `Win32_Foundation`), declarado em `src-tauri/Cargo.toml`. Funções em `src-tauri/src/backup.rs`: `dpapi_protect_bytes` e `dpapi_unprotect_bytes`.
- Limite de 64 MB por categoria e 2.000 arquivos por categoria na coleta; leitura aceita até 128 MB.

### O que o DPAPI significa na prática

O backup v2 só é decifrado pela **mesma conta Windows** (mesmo usuário, mesma máquina) que o criou.
Sem essa conta, `CryptUnprotectData` falha e a restauração é bloqueada com mensagem explícita.
O arquivo `.zentra-backup` v2 aberto em editor de texto mostra JSON com `payload_b64` ilegível
(bloco binário cifrado em Base64), não os dados originais.

---

## 3. Formato v1 (legado, sem criptografia)

Arquivo JSON UTF-8 com o mesmo nome de extensão:

```json
{
  "format": "zentra-backup",
  "formatVersion": 1,
  "createdAt": "...",
  "createdAtMs": 0,
  "appVersion": "...",
  "encrypted": false,
  "containsCredentials": false,
  "categories": ["..."],
  "payload": { "<categoria>": { "<arquivo>": "<Base64 do arquivo>" } },
  "integrity": { "algorithm": "sha256", "digest": "<SHA-256>" },
  "headerHash": "<SHA-256 opcional>"
}
```

- `integrity.digest` cobre `format`, `formatVersion`, `createdAt`, `appVersion`, `categories` e `payload` (`compute_digest`).
- `headerHash` (novo, opcional) cobre `{ version, encrypted, containsCredentials, createdAtMs, payloadSha256 }`.
- v1 **não** tem criptografia. Os arquivos ficam legíveis em Base64.
- v1 antigo sem `headerHash` continua restaurável, com os avisos "Backup antigo (v1) — sem criptografia." e "Metadata sem integridade verificada (headerHash ausente).".
- v1 com `headerHash` inválido, ou v1 adulterado no `integrity.digest`, é rejeitado.
- v1 com `encrypted = true` ou `containsCredentials = true` é rejeitado; use v2.
- A UI de inspeção e a mensagem de restauração mostram o aviso de v1 antigo.

A criação atual grava sempre v2. A gravação v1 fica apenas para leitura/restauração de arquivos existentes e teste de retrocompatibilidade.

---

## 4. Fluxo de criação

1. UI: Configurações → Dados e backups → marcar categorias → rótulo opcional → **Criar backup**.
2. Frontend (`src/components/settings/DataBackupPanel.tsx`) chama `createBackup` (`src/lib/prototypeBridge.ts`) → comando Tauri `backup_create` (`backup.rs`).
3. Backend coleta os arquivos selecionados, monta `categories` + `payload`, calcula `containsCredentials`, cifra o conteúdo interno com DPAPI, monta `manifest` e `headerHash`, e grava em `<pasta de dados>/backups/<rotulo>-<AAAAMMDD-HHMMSS>.zentra-backup` por escrita atômica.
4. Resultado exibido: nome, tamanho, caminho, `headerHash` (exibido como integridade SHA-256) e categorias.
5. Depois de gravar com sucesso, a retenção remove os backups antigos acima do limite (seção 6).

## 5. Fluxo de inspeção e restauração

1. UI lista os arquivos `.zentra-backup` da pasta `backups/` via `backups_list`.
2. **Inspecionar** chama `backup_inspect`: valida `headerHash`, decifra o payload v2 (ou lê v1), confere `integrity.digest` no v1, mostra categorias, conflitos com o estado atual e avisos.
3. O usuário escolhe categorias e confirma em duas etapas. A restauração só ocorre se a integridade estiver válida.
4. Antes de gravar qualquer arquivo, o backend cria um backup de segurança completo `pre-restore-<carimbo>.zentra-backup` **no mesmo formato v2** (DPAPI + `headerHash`, via `create_backup_at`) com todas as categorias. O backup que está sendo restaurado é protegido contra a retenção.
5. O backend grava os arquivos selecionados por `atomic_write`. Apenas sobrescreve arquivos presentes no backup; não apaga arquivos extras das pastas restauradas. Categorias vazias geram aviso e nada é alterado.
6. Em sucesso, registra evento no log de diagnóstico (se ativado) e devolve `safetyBackup` e `warnings`.

### Rollback em restauração parcial

- Antes de cada escrita, o backend guarda em memória se o arquivo de destino existia e o seu conteúdo original.
- Se uma escrita falhar no meio, os arquivos já gravados são revertidos em ordem inversa: os que existiam voltam ao conteúdo original; os novos são removidos.
- Se a reversão automática também falhar, o erro informa os caminhos com problema e o nome do backup de segurança `pre-restore-*` para restauração manual.
- O backup de segurança é criado **antes** de qualquer gravação.

---

## 6. Retenção de backups

Aplicada em `backup.rs` (`prune_old_backups`) **após** toda criação bem-sucedida (backup normal pela UI ou `pre-restore` do fluxo de restauração).

| Tipo (prefixo do nome) | Pool | Limite | Ação |
|---|---|---|---|
| demais `*.zentra-backup` | `backup` | 10 mais recentes | Remove os mais antigos acima do limite |
| `pre-restore-*` | `pre-restore` | 10 mais recentes | Limpeza separada dos backups normais |
| `migration-*` (arquivos e pastas) | — | permanente | Nunca é removido |
| `migration-<carimbo>/` (pasta) | — | permanente | Não é `.zentra-backup`; nunca é tocada |

- Ordem de recência: data de modificação do arquivo (mais recente primeiro), depois o sufixo numérico de colisão do nome (`...-2`, `...-3`) e o nome.
- Proteção na operação atual: o arquivo recém-criado e o backup que está sendo restaurado (`restore_backup_at`) nunca são apagados. O arquivo protegido conta no limite; se ele estiver entre os mais antigos, o pool pode ficar temporariamente com um item além do limite e esse item não é removido.
- Falha ao remover um arquivo antigo não interrompe a criação do backup.
- Quando remove algo, a limpeza grava um evento `prune-backups` no log de diagnóstico (nomes dos arquivos removidos, sem conteúdo).
- Backups v1 existentes entram no pool `backup` como qualquer `.zentra-backup`.
- Se o nome base voltar a ficar livre, a próxima criação pode reutilizá-lo; o conteúdo é sempre do backup mais novo.

---

## 7. Migração legada 1.0.1.10 → 2.0

O fluxo de migração (`src-tauri/src/splash.rs`, `step_prepare_migration`) cria a pasta
`<pasta de dados>/backups/migration-<carimbo>/` com:

- `legacy-settings.json` (cópia de `settings.json` da versão anterior);
- cópia de `data/providers.json` da versão anterior;
- `manifest.json` com nomes, tamanhos e SHA-256 de cada arquivo copiado.

Essa pasta **não** é um `.zentra-backup`, não aparece na lista da UI e não é restaurada por comando.
Se `providers.json` legado contiver credencial não vazia (`apiKey`, `token`, `secret`, `password`, `senha`),
a cópia é protegida com o mesmo DPAPI e gravada como `legacy-data-providers.dpapi`; o arquivo legado
original não é alterado. Sem credencial, a cópia continua como `legacy-data-providers.json`.
Essa proteção foi aplicada para novas migrações; pastas `migration-*` antigas criadas antes desta
versão com credencial em claro devem ser tratadas manualmente (recomendação: remover a cópia legada
ou recriá-la protegida após confirmar que não é mais necessária).

---

## 8. Limitações conhecidas

- **v2 não é portável:** DPAPI usa a conta Windows atual. Outra máquina ou outra conta não decifra.
  Para transferir dados entre máquinas será necessário um formato v3 com senha/chave portátil (fora do escopo atual).
- **Retenção fixa:** 10 backups por tipo (`backup` e `pre-restore`); o limite não é configurável pela UI. Um arquivo protegido na operação atual não é apagado mesmo acima do limite.
- **Sem exclusão de extras na restauração:** arquivos atuais que não estão no backup permanecem nas pastas restauradas.
- **Categorias ainda vazias:** provedores, roteamento e sessões só entram quando o Core persistir esses dados.
- **Log rotacionado fora do backup:** apenas `logs/diagnostics.log` é incluído, não `diagnostics.1.log`.
- **Ponteiro de pasta de dados fora do backup:** `data-location.txt` não é incluído em nenhuma categoria.
- **Manifestos com caminho do usuário:** manifestos criados manualmente podem conter caminhos absolutos; em outra conta/máquina esses caminhos podem não existir.
- **Sem teste de restauração em outra conta Windows:** coberto apenas por teste automatizado no mesmo ambiente e por validação manual recomendada.

## 9. Como transferir entre máquinas (orientação)

1. Em outra **mesma conta Windows** na mesma máquina ou domínio? DPAPI de usuário não acompanha outra conta; não é garantido em outro perfil.
2. Para outra máquina/conta, o v2 **não funciona**. Não há senha nem chave exportável.
3. Alternativa atual: exportar manualmente os arquivos de `<pasta de dados>` (`settings.json`, `appearance.json`, `manifests/`) para a pasta equivalente na outra máquina. Preferências são reinterpretadas pelos padrões; manifestos com caminhos podem precisar de ajuste.
4. Um formato v3 portátil com senha (por exemplo, derivação de chave + criptografia autenticada) fica para decisão futura.

## 10. Testes automatizados relevantes

Em `src-tauri/src/backup.rs` (`cargo test`):

- `create_inspect_and_restore_roundtrip_with_safety_backup` — v2 criar, inspecionar, restaurar e backup de segurança.
- `tampered_v2_metadata_or_payload_is_rejected` — alteração de `payload_b64` ou `containsCredentials` rejeitada.
- `v2_marks_contains_credentials_from_providers_without_leaking` — `containsCredentials` calculado e segredo ausente do JSON.
- `v1_with_headerhash_restores_and_old_v1_warns_about_metadata` — v1 com e sem `headerHash`.
- `v1_tampered_headerhash_is_rejected` — metadados v1 adulterados rejeitados.
- `restore_failure_rolls_back_partial_changes` — falha no meio da restauração reverte o estado.
- `backup_from_one_root_restores_into_another_temporary_root` — mesmo usuário Windows, outra pasta de dados temporária.
- `pre_restore_safety_backup_is_v2_dpapi` — `pre-restore-*` criado no formato v2 (DPAPI + `headerHash`, sem campos v1 e sem conteúdo em claro).
- `retention_keeps_ten_newest_per_pool_and_preserves_migration` — 12 backups normais → 10; 11 `pre-restore-*` → 10; `migration-*` preservado.
- `prune_never_deletes_protected_backup_in_use` — o backup em uso não é removido pela retenção.
- `rejects_unsafe_names_unknown_categories_and_empty_selection` — validações de segurança.
