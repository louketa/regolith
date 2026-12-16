<h1 align="center">crater</h1>

<p align="center">
  <b>Um painel de controle de terminal para tudo que você roda no dia a dia.</b><br>
  Sistemas e projetos, <code>lazygit</code> e <code>lazydocker</code> embutidos, GPU, abas feitas por manifesto — tudo em um único TUI, com o tema do seu terminal.
</p>

<p align="center">
  <i>Hoje o crater tem duas caras para o mesmo backend: este TUI (<code>hub</code>) e uma GUI em janela (<code>gui/</code>, wry + HTML/CSS, Windows e Arch). Os dados ficam em <code>crates/core</code> e toda mudança vale para os dois: veja <a href="../docs/paridade-tui-gui.md">docs/paridade-tui-gui.md</a>.</i>
</p>

<p align="center">
  <img src="docs/screenshots/systems.png" alt="Aba Sistemas do crater: projetos agrupados, estado de cada sistema e log" width="900">
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024-orange?logo=rust">
  <img alt="ratatui" src="https://img.shields.io/badge/ratatui-0.30-blueviolet">
  <img alt="Plataforma" src="https://img.shields.io/badge/Linux%20%2F%20WSL2-tmux%20friendly-informational">
</p>

---

## Por que existe

Quem trabalha com vários projetos acaba com um monte de janelas: um terminal para subir o backend, outro para o front, `docker compose ps` num terceiro, `git status` em cada repo, `lazygit` aqui, `lazydocker` ali. O `hub` junta isso numa tela só:

- **liga/desliga** cada sistema (ou o projeto inteiro) com uma tecla;
- **abre o `lazygit`/`lazydocker` certo** para o sistema que está selecionado — sem digitar `cd`;
- mostra **visões prontas** (git de todos os repos, containers de todos os projetos) numa aba só, separadas por projeto;
- **qualquer coisa vira aba** escrevendo um `.toml` de poucas linhas;
- segue **o tema do seu terminal** e troca de cor ao vivo.

## Tour

### Sistemas, agrupados por projeto
`hub` (sem argumentos) lista **todos** os projetos de uma vez. `Enter` liga/desliga o sistema selecionado, `P` liga o projeto todo, `X` desliga o projeto todo (pede confirmação). O estado vem das **portas**: se você subiu algo por fora do hub, ele aparece como "rodando" do mesmo jeito.

### `m` — abrir em… lazygit / lazydocker
Com o cursor num sistema, uma tecla abre as opções. O hub **infere** o que abrir a partir do diretório do sistema:

| Ferramenta | O que ele descobre | Como abre |
|---|---|---|
| `lazygit` | a raiz do repositório git (sobe os diretórios até achar `.git`) | `lazygit` rodando na raiz do repo |
| `lazydocker` | o `docker-compose.yml` / `compose.yaml` do sistema | `lazydocker -f <compose>`, restrito ao projeto compose daquele sistema |

Se algo não existe para aquele sistema (sem repo, sem compose), a opção aparece **indisponível, com o motivo**.

<p align="center">
  <img src="docs/screenshots/menu.png" alt="Menu abrir em… com lazygit e lazydocker" width="780">
</p>

### lazygit e lazydocker de verdade, dentro de uma aba
Não é um atalho que fecha o hub: cada sessão é um **terminal embutido** (PTY + emulador `vt100`) numa aba própria — `lazygit:acme-api`, `lazydocker:globex-stack`. Elas **continuam vivas** quando você troca de aba, abrir de novo o mesmo sistema só volta para a sessão existente, e quando o tema muda elas reiniciam sozinhas para reler as cores.

<p align="center">
  <img src="docs/screenshots/lazygit.png" alt="lazygit embutido numa aba do hub" width="49%">
  <img src="docs/screenshots/lazydocker.png" alt="lazydocker embutido, restrito ao compose do projeto" width="49%">
</p>

Ao abrir uma sessão, o hub faz o slide para a aba nova. Se o programa demorar mais de ~120 ms para pintar o primeiro frame (um repo grande no `lazygit`, o `lazydocker` conectando no Docker), um cartão **“abrindo …”** com spinner ocupa a tela até ele aparecer (no mínimo ~400 ms, para não piscar; no máximo 10 s) e então o app entra com o mesmo slide. Programas rápidos entram direto, sem cartão. O próprio hub abre com o mesmo zoom, crescendo a partir de uma tela vazia. `HUB_NO_ANIM=1` desliga os slides e o zoom.

> **Teclas dentro de uma sessão:** tudo vai para o programa. Os comandos do hub ficam atrás do prefixo **`Ctrl+\`**:
> `]` / `[` próxima/anterior aba · `s` volta aos Sistemas · `x` fecha a sessão · `r` reinicia · `q` sai do hub · `\` envia um `Ctrl+\` ao programa.
>
> O `lazydocker` mostra, no painel esquerdo, também containers e imagens soltos do host — é o comportamento dele; os **Services** são só os do compose do projeto.

### Abas dinâmicas: uma aba por assunto, uma seção por projeto
Manifestos de projetos diferentes com o **mesmo nome** viram **uma aba só**, com um bloco por projeto — sem abas duplicadas.

<p align="center">
  <img src="docs/screenshots/tab-git.png" alt="Aba GIT com uma seção por projeto" width="49%">
  <img src="docs/screenshots/tab-docker.png" alt="Aba DOCKER" width="49%">
</p>

### Modo GPU
Painel da GPU NVIDIA (clocks, potência e modos Economia/Desempenho), feito para quem precisa travar os clocks da placa no Windows. As ações **não rodam `nvidia-smi` no hub**: viram pedidos para um daemon elevado — veja [Segurança](#segurança--a-trava-da-gpu). Na mesma aba **MODOS** fica a seção **Modo QWEN** (servidor local de LLM e agentes): as duas seções ficam empilhadas, cada uma com sua barra (`▾` aberta, `▸` recolhida, com um resumo ao vivo), e `h`/`l` (ou ←/→) escolhem qual está aberta.


### Temas — tecla `t`
O hub lê a paleta ativa do motor [`theme`](#tema) e **troca de cor ao vivo**, em todas as abas (inclusive nas do lazygit/lazydocker, que reiniciam para reler o tema).

Os **temas** não são uma aba da barra: abrem com `t` na aba SISTEMAS (como o `b` do btop) e `t`/`q` fecham e voltam para onde você estava. A tela lista as paletas com **prévia ao vivo**: `j`/`k` aplica a prévia (o hub, o tmux e os shells abertos recolorem na hora), `Enter` aplica de verdade em tudo (WezTerm, nvim, bat, btop…), `Esc` volta ao tema ativo. O visual **original** (`classic`) fica separado, num bloco próprio no fim da lista: `j`/`k`/`g`/`G` percorrem só os temas e a tecla `o` vai até o original (a partir dele, `j`/`k` voltam ao último tema usado). Sair da aba ou fechar o hub com uma prévia na tela restaura o tema ativo — nada fica "meio trocado".

<p align="center">
  <img src="docs/screenshots/themes.png" alt="Aba TEMAS com prévia ao vivo e as cores da paleta" width="780">
</p>

<table>
  <tr>
    <td><img src="docs/screenshots/theme-dracula.png" alt="Tema Dracula"></td>
    <td><img src="docs/screenshots/theme-nord.png" alt="Tema Nord"></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/theme-gruvbox-dark.png" alt="Tema Gruvbox Dark"></td>
    <td><img src="docs/screenshots/theme-catppuccin-mocha.png" alt="Tema Catppuccin Mocha"></td>
  </tr>
</table>

---

## Instalação

Requisitos: Rust (edição 2024), Linux/WSL2. Opcionais: `lazygit` e `lazydocker` (abas embutidas), `docker`, `tmux`.

```bash
git clone git@github.com:oxid-moon/regolith.git ~/repo/regolith
cd ~/repo/regolith/crater
cargo build --release
install -m755 target/release/hub ~/.local/bin/hub

# pasta de projetos (um link para a do repo; pode ser um diretório seu)
mkdir -p ~/.config/regolith && ln -sfn ~/repo/regolith/crater/projects ~/.config/regolith/projects
```

As pastas de runtime são `~/.config/regolith`, `~/.cache/regolith` e `~/.local/share/regolith`. Antes ficavam em `~/.config/oxid-moon` e, mais atrás, em `~/.config/hub-tui` (e equivalentes): na primeira execução o `hub` (ou o `hub-bot-worker`) renomeia a pasta antiga mais recente e deixa um link `oxid-moon → regolith` e `hub-tui → regolith` no lugar, que não devem ser apagados (um `hub` antigo em outra máquina ainda os usa). Se só uma pasta antiga existir e a troca falhar, ela continua sendo lida. Motivo do nome novo: `docs/renomeacao-regolith.md`. A regra mora no crate `crates/paths`.

Uso:

```bash
hub                    # todos os projetos de ~/.config/regolith/projects
hub --project acme  # só um (repetível); alias sugerido: alias acme='hub --project acme'
hub gpu                # abre a aba MODOS na seção GPU   (sistemas | gpu | qwen)
hub --config a.toml --tabs pasta/   # um registro e abas avulsos, sem a listagem automática
```

Abrir sempre numa janela do tmux (via [tmuxp](https://tmuxp.git-pull.com/)):

```yaml
- window_name: hub
  start_directory: /home/voce
  panes:
  - shell_command: hub
```

## Teclas

| Onde | Tecla | Ação |
|---|---|---|
| **Global** | `[` `]` | aba anterior / próxima |
| | `?` | ajuda: teclas globais e da aba na tela (qualquer tecla fecha) |
| | `q`, `Ctrl+C` | sair (encerra só o que o hub iniciou) |
| **Sistemas** | `1` `2` `,` `.` | sub-aba (grupo) pelo número (`,` e `.` alternam) |
| **Sistemas** | `j` `k` / setas | mover |
| | `Enter`, `Espaço` | ligar/desligar o sistema selecionado (no cabeçalho de um projeto: recolher/expandir a lista) |
| | `h` / `l` | recolher / expandir o projeto sob o cursor (o estado não é salvo) |
| | `s` / `x` | iniciar / parar |
| | `P` / `X` | iniciar / parar **o projeto todo** (`X` pede `y/n`) |
| | `m` | menu **abrir em…** (lazygit / lazydocker / nvim / pgcli / lazysql) |
| | `i` | abrir o ATAC (cliente de API em TUI, `cargo install atac`) numa sessão embutida; com sistema selecionado usa `atac -d <pasta-do-sistema>/.atac` (coleções por projeto; a `.atac/` pode ser versionada, mas ignore `atac.log` e ambientes com segredo no `.gitignore` do projeto, o hub não mexe nele), sem sistema usa o diretório global do atac; também achado em `~/.cargo/bin`; também no menu `m` e no Início |
| | `z` | abrir o WhatsApp ([wptui](https://github.com/Andiveli/wptui), binário `wp-tui`, baixe das [releases](https://github.com/Andiveli/wptui/releases) e ponha no PATH ou em `~/.local/bin`) numa sessão embutida, global (roda em `$HOME`); cliente **não oficial**: use um número secundário; também no menu `m` e no Início |
| | `g` / `d` / `b` / `w` / `f` | abrir direto no lazygit / lazydocker / btop / wtf / spotify (btop, wtf e spotify são abas globais; o spotify é o `spotatui` (AUR `spotatui-bin`); o wtf vem de `go install github.com/wtfutil/wtf@latest`, também achado em `~/go/bin`) |
| | `n` (no menu `m`) | abrir o repo no nvim, embutido numa aba do hub |
| | `a` (no Início) | **Claude** numa nova janela (aba) do tmux, ou em sessão embutida fora do tmux: abre um popup com `claude-work` (`w`) e `claude-personal` (`p`), na pasta do sistema selecionado (ou `$HOME`) |
| | `c` / `l` (no menu `m`, e no Início) | **pgcli** no banco do sistema (campo `db`) / **lazysql** (entra direto no banco do sistema; sem `db`, abre o seletor das suas conexões) |
| | `o` | abrir a URL do sistema no navegador |
| **Abas dinâmicas** | `j` `k` | mover entre as linhas (atravessa as seções) |
| | `r` | atualizar agora |
| | tecla da ação | executa a ação da seção sob o cursor (com `y/n` se `confirm = true`) |
| **TEMAS** (`t` nos SISTEMAS) | `j` `k` / `g` `G` | pré-visualiza o tema sob o cursor |
| | `Enter`, `Espaço` | aplica o tema (`theme set`) |
| | `o` | vai ao visual original (`classic`), separado da lista |
| | `Esc` | volta ao tema ativo |
| | `t` / `q` | fecha os temas e volta à aba anterior |
| **Sessão (lazygit/lazydocker)** | `Ctrl+\` + `]` `[` `s` `x` `r` `q` | comandos do hub (o resto vai ao programa) |
| **MODOS (GPU/QWEN)** | `h` `l` / `←` `→` | abre a seção GPU / QWEN |
| | `Tab`, `1`–`4`, `Enter`, `a`, `r`, `X`, `i`, `p`, `d`, `t` | painéis e ações de cada seção |

## Projetos

Um projeto é uma **pasta** com `services.toml` e, opcionalmente, `tabs/`. Criou a pasta, ele aparece na lista — sem recompilar.

```
projects/
├── acme/
│   ├── services.toml
│   └── tabs/{10-docker.toml,20-git.toml}
├── loja/                  # ambiente local
│   ├── services.toml
│   └── tabs/…
└── loja-prod/             # produção: containers por ssh + worker apontando para a API de prod
    └── services.toml
```

Cada projeto é uma seção da aba Sistemas (cabeçalho, `P` rodar tudo, `X` parar tudo): para separar ambientes, crie uma pasta por ambiente (`loja`, `loja-prod`). As sub-abas da lista são os grupos de `modos.toml` (na aba **Criar** ou na pasta [`configuracoes/`](../configuracoes/README.md)); sem o arquivo, projeto terminado em `-prod` vai para **Produção** e o resto para **Local**.

Também entram, sem rótulo de projeto, `~/.config/regolith/services.toml` e `tabs/` (ou o que você passar em `--config`/`--tabs`, que desligam a listagem automática). Há exemplos avulsos em `examples/tabs/`.

### `services.toml` — os sistemas

```toml
[back]                                   # id (o log fica em ~/.cache/regolith/<projeto>-<id>.log)
name        = "Acme — Backend"
description = "API Laravel (Octane/Swoole) em Docker."
url         = "http://localhost"         # tecla `o`
ports       = [80]                       # "rodando" = TODAS as portas respondem
cwd         = "~/repo/work/acme-backend"   # onde os comandos rodam — e de onde o hub infere repo/compose
pre         = ["make start-octane"]      # roda até terminar, antes do start (ex.: containers)
start       = "npm run serve"            # processo de longa duração (morre ao sair do hub)
stop        = ["make stop"]              # comandos extras no Parar
check       = "ssh host '…' | grep -qx php"   # opcional: exit 0 = rodando (sistema fora desta máquina); ver abaixo
```

Sem `ports`, o sistema conta como **rodando** enquanto o processo do `start` que o hub subiu estiver vivo (ex.: o worker de bots). O projeto `loja` tem o `bot-worker` (config padrão) e o `loja-prod` tem o `bot-worker-prod` (`HUB_BOTS_CONFIG=~/.config/regolith/bots-prod.toml`).

O estado é calculado pelas portas: **parado** (nenhuma), **parcial**, **iniciando** (o hub subiu mas ainda não respondeu) e **rodando**. Containers só caem no *Parar*; processos do `start` também morrem quando o hub fecha.

Com `db = "alias"` o sistema ganha o **pgcli**: o valor é o nome de uma entrada do `[alias_dsn]` do `~/.config/pgcli/config`, que guarda a conexão e a senha. O hub só roda `pgcli -D <alias>`, então nenhuma credencial passa por argumento. O lazysql usa o mesmo `db`: lê a conexão desse alias e entra direto no banco, com a senha só no ambiente (`PGPASSWORD`), nunca no argumento. Sem `db`, o `c` no menu `m` aparece como indisponível e o `l` abre o seletor; no Início, o `c` abre o pgcli no banco do sistema selecionado em Sistemas (ou no padrão do pgcli).

Com `check`, o estado vem do comando (exit 0 = **rodando**, senão **parado**), não das portas: serve para o que roda em outra máquina. O hub o reexecuta em segundo plano a cada ~5s (sem travar a tela) e logo após iniciar/parar; use `ssh -o BatchMode=yes -o ConnectTimeout=5` para nunca pedir senha nem pendurar. O projeto `loja-prod` usa isso: uma linha por container do `docker-compose.prod.yml` em `prod-box`, com `pre` = `up -d <serviço>` e `stop` = `stop <serviço>` via ssh. **`x`/Enter derrubam produção sem confirmação** (só o `X` do projeto inteiro pergunta).

### `tabs/*.toml` — abas feitas por manifesto

```toml
name        = "GIT"                      # abas de projetos diferentes com o MESMO nome viram uma aba só
description = "branch e arquivos alterados de cada repo"
cwd         = "~/repo/work"
source      = '''                        # comando (bash, timeout de 15 s); a saída vira a tela
for d in acme-backend acme-frontend; do
  printf '%s\t%s\t%s\n' "$d" "$(git -C "$d" branch --show-current)" "$(git -C "$d" status --porcelain | wc -l)"
done
'''
refresh     = 5                          # segundos, só com a aba visível; 0 = só na tecla r
format      = "tsv"                      # lines (padrão) | tsv | json (array ou um objeto por linha)
view        = "table"                    # list (padrão) | table | text
columns     = ["repo", "branch", "alterados"]

[[actions]]
key     = "R"                            # não pode ser j k r q [ ]
label   = "reiniciar"
run     = 'docker restart "$FIELD_NAMES"'
confirm = true                           # pede y/n
```

A linha selecionada chega à ação **só por variáveis de ambiente** — `ROW`, `COL_1…n` e `FIELD_<COLUNA>` — e nunca é colada no comando, então nomes esquisitos (`$(rm -rf x)`) continuam sendo apenas dados. Um manifesto inválido não derruba nada: aparece na aba com o erro.

## Worker de bots

`hub-bot-worker` (`crates/bot-worker`) é um processo à parte que busca jobs na fila do backend (modelo pull: o servidor nunca chama o seu PC), roda o executor local do tipo do job e devolve o resultado. Sem dependência HTTP: usa o `curl` do sistema, com URL e token passados por stdin (não aparecem no `ps`).

Config em `~/.config/regolith/bots.toml` (ou `HUB_BOTS_CONFIG`). Ele guarda tokens: use `chmod 600` (o worker avisa no stderr, uma vez, se o arquivo for legível por grupo/outros). Sem o arquivo, ele imprime um exemplo e sai com erro:

```toml
base_url     = "http://localhost:8000"   # ou https://bots.example.com
worker_token = "..."                     # = BOT_WORKER_TOKEN do backend (ou env BOT_WORKER_TOKEN)
# worker_id    = "meu-pc"                # padrão: hostname
# poll_seconds = 10
# telegram_token = "123:ABC"             # liga o telegram.dispatch embutido (ou env BOT_TELEGRAM_TOKEN)
# telegram_api_base = "https://api.telegram.org"   # só para testes com um fake da Bot API

# [suppliers.shopee]                     # liga o supplier.import embutido (ou env BOT_SHOPEE_APP_ID / BOT_SHOPEE_SECRET)
# app_id   = "..."                       # AppID da Shopee Affiliate Open API
# secret   = "..."
# endpoint = "https://open-api.affiliate.shopee.com.br/graphql"   # opcional; só https (http apenas para localhost/127.0.0.1/[::1])
# item_delay_ms = 2000                   # opcional (0..60000): pausa entre itens do supplier.price_sync

[executors."meu.tipo"]                   # um por tipo de job com executor externo
command = ["/home/eu/bots/telegram", "--send"]
cwd     = "~/bots"                       # opcional
```

```bash
cargo build --release -p bot-worker
target/release/hub-bot-worker            # ou pelo hub: sistema "Worker de bots" do projeto loja
```

- **Executor**: processo filho com o payload do job em JSON no **stdin** e env `BOT_JOB_ID`, `BOT_JOB_TYPE`, `BOT_LIMITS_JSON`, `BOT_CONFIG_JSON` (env limpo: só `PATH`/`HOME`; o token do worker nunca vai ao filho). Exit 0 = `ok` e `result` é a última linha de stdout que for um objeto JSON (senão `{}`); exit != 0 = `failed` com a última linha de stderr/stdout como `error`. Segredos dos bots ficam no ambiente do executor, nunca na fila.
- **Contrato** (`/api/worker`): `jobs/claim` a cada `poll_seconds` (204 = sem job); `jobs/{id}/heartbeat` a cada ~`lease_seconds/4` (mín. 5 s) com as últimas 100 linhas de log; `stop` ou 409 mata o filho (SIGTERM e, após 5 s, SIGKILL no grupo) e **não** chama `complete`; `jobs/{id}/complete` ao fim (repete só em erro de rede/5xx/429; 4xx permanente não repete). 401, 429, 5xx e falha de rede viram backoff (até 5 min) e nunca derrubam o worker. Um job por vez.
- **`echo`**: tipos embutidos (`echo` e `echo.test`) para testar o fluxo sem scripts (espera 1 s e devolve `{"echo": <payload>}`); valem quando não há `[executors.echo]`/`[executors."echo.test"]`. O backend exige `type` do job no formato `<tipo do bot>.<nome>`, por isso o painel Bots enfileira `echo.test` para bots do tipo `echo`.
- **`telegram.dispatch`** (embutido, em processo): ativo quando há `telegram_token` (ou `BOT_TELEGRAM_TOKEN`); sem token o worker nem pede esse tipo na fila (outro worker/PC não perde jobs). Para cada `target` do payload, em ordem, faz `sendMessage` na Bot API (mesmos parâmetros, truncamento em 4096 e mensagens PT-BR do backend; `external_id` = `message_id`) e devolve `{"deliveries":[{target_id,status:sent|failed|skipped,external_id,error}],"sent","failed","skipped"}` com `status:"ok"` sempre que rodou (`failed` só para token ausente/payload inválido). Um `[executors."telegram.dispatch"]` no config tem prioridade sobre o embutido. O heartbeat segue em paralelo; `stop`/409/SIGTERM interrompem até as esperas e não chamam `complete`. Exceção: SIGINT/SIGTERM do worker no meio do job envia um `complete` `failed` ("Worker interrompido") com as entregas parciais (restantes `skipped`), em uma única tentativa. Os limites do bot são aplicados aqui:
  - **Janela** `window_start`/`window_end` (`HH:MM` no `timezone` do bot; cruza meia-noite; ambos nulos = 24h; início = fim = sem restrição): fora dela nada é enviado e todos os destinos viram `skipped` ("Fora da janela de horário"). A hora local vem de `TZ=<zona> date +%H:%M` (uma chamada por job; sem crate `chrono`).
  - **Intervalo** aleatório uniforme entre `min_interval_seconds` e `max_interval_seconds` (nulo = 0; só um = fixo) ENTRE mensagens, nunca antes da primeira (aleatoriedade de `/dev/urandom`).
  - **`max_per_hour`**: janela deslizante de 1 h dos envios `sent` em `~/.cache/regolith/telegram-sent.json` (env `HUB_TELEGRAM_SENT` troca o caminho; lista única de timestamps, compartilhada entre bots do worker). Sobrevive a reinício; arquivo corrompido recomeça vazio. Ao atingir o teto, o resto vira `skipped` ("Limite por hora atingido").
  - Contador ilegível: se `telegram-sent.json` existe mas está inválido/ilegível, o job falha (`failed` geral, "Contador por hora ilegível ...") sem enviar nada, até você apagar o arquivo; arquivo inexistente = lista vazia.
  - **429** com `retry_after` <= 30 s: espera e reenvia a mesma mensagem 1 vez; maior: `failed` com a mensagem mapeada. Falha de CONEXÃO (curl não resolveu/conectou): até 2 novas tentativas; timeout nunca é repetido (o destino fica `failed` com "Tempo esgotado; a mensagem pode ter sido enviada").
  O token vai só na URL, por stdin do `curl -K -`; nunca em argv, log, `Debug`, erro ou resultado (qualquer texto com o token é sanitizado) e nunca no ambiente de filhos.
- **`supplier.import`** (embutido, em processo): busca ofertas de afiliado de um fornecedor no SEU PC (o servidor só enfileira e recebe o resultado). Ativo quando há ao menos um `[suppliers.<slug>]` com `app_id` e `secret` (ou as envs `BOT_<SLUG>_APP_ID`/`BOT_<SLUG>_SECRET`, que têm prioridade); sem credencial o worker nem pede esse tipo. Credenciais só ficam no config/env do PC: vão ao `curl` por stdin, nunca em argv, log, `Debug`, erro ou resultado. Payload (≤8 KB, senão `failed`; sem segredos): `{supplier, rule_id, keyword (≤100 caracteres), sort: best_selling|highest_discount, limit (≤25), page (1..100)}`; valores fora disso falham o job. Um `endpoint` customizado só pode ser `https://` (ou `http://` para localhost/127.0.0.1/[::1], para testes). Se a thread do fetch der panic, o job vira `failed` ("fetch panicked") e o worker continua. Resultado: `{"offers":[{external_id, name (≤120), description, image (https ≤255), affiliate_url (https ≤2048), price_cents, original_price_cents, discount_percent, sales, shop_name, rating}]}`; se passar de 32 KB, a lista é cortada pelo fim (JSON continua válido) e o corte vai ao log do job. Slug sem fetcher (`src/supplier.rs`, mapa slug -> `Fetcher`) = `failed` "no fetcher for supplier X"; erro de rede/HTTP/GraphQL = `failed` com mensagem curta. Heartbeat/`stop`/409/SIGTERM como no `telegram.dispatch`; `complete` com o retry de sempre.
  - **`shopee`** (`src/supplier/shopee.rs`): GraphQL `productOfferV2` em `https://open-api.affiliate.shopee.com.br/graphql` (POST `{"query": ...}`), header `Authorization: SHA256 Credential=<app_id>, Timestamp=<ts>, Signature=sha256(app_id+ts+corpo exato+secret)`. `best_selling` = `sortType 2`; `highest_discount` busca por relevância (`sortType 1`) e reordena por `discount_percent` desc (a Shopee não tem sort por desconto). Mesmas regras de descarte e mapeamento do backend (`ShopeeOffer.php`): sem id/nome, link ou imagem não-https, imagem >255 / link >2048, preço <= 0 ou período já encerrado. Dependência nova: `sha2` (já no `Cargo.lock` como transitiva).
  - Testar: `BOT_SHOPEE_APP_ID=... BOT_SHOPEE_SECRET=... target/release/hub-bot-worker` com a regra de fornecedor enfileirando `supplier.import` no backend. O painel Bots lista esses jobs normalmente (o tipo do job é só texto); o `e` continua enfileirando apenas `echo.test` (um `supplier.import` manual exigiria `rule_id` real do backend).
- **`supplier.price_sync`** (embutido, em processo): confere o preço atual de produtos JÁ cadastrados, por `external_id`, no SEU PC. Ativo nas mesmas condições do `supplier.import` (credencial do fornecedor; sem ela o tipo nem é pedido). Payload (≤8 KB; sem segredos): `{supplier, run_id, items:[{external_id}]}` com 1..50 itens; `external_id` = texto só com dígitos (1..18). Item inválido vira `error` só para ele (sem requisição); `external_id` repetido é consultado uma vez e as demais ocorrências repetem o resultado (sem nova requisição nem pausa); payload inválido, fornecedor sem credencial/sem implementação ou panic ("fetch panicked") = job `failed`. Faz UMA consulta GraphQL `productOfferV2(itemId: N, limit: 1)` por item, em série e na ordem do payload (o `itemId` é sempre um inteiro literal formatado de `u64`, nunca texto cru; assinatura e timestamp novos a cada requisição), com pausa de `item_delay_ms` (padrão 2000 ms, em `[suppliers.<slug>]`) ENTRE as consultas, cancelável. Resultado (≤32 KB, `complete` `ok`): `{"items":[{external_id, status, price_cents, original_price_cents, discount_percent}]}`, um objeto por item, na mesma ordem; fora de `ok` os três números são `null`; sem link nem imagem.
  - **Status**: `ok` (oferta válida: `price_cents` = `priceMin*100` arredondado, inteiro 1..4.000.000.000; `original_price_cents`/`discount_percent` derivados de `priceDiscountRate` como no import, `null` sem desconto 1..99, nunca 0; original acima de 4.000.000.000 zera os dois); `not_found` (consulta OK com `nodes` vazio ou outro `itemId`); `unavailable` (`priceMin` <= 0 ou `periodEndTime` > 0 já vencido, inclusive `== agora`); `error` (transitório: rede, HTTP não-2xx, JSON inválido, 429, código 10030 (rate limit), 10020/10035 (credencial), `priceMin` ausente/nulo/ilegível (mudança de schema não desativa produtos) ou preço fora da faixa; NUNCA vira `not_found`).
  - **Interrupção do lote**: 429, código 10030 ou erro de credencial param o lote na hora: o item atual e os restantes viram `error` e o job completa `ok`. Erro de rede/HTTP em um item só marca esse e segue; 3 `error` seguidos também param o lote (resto = `error`).
  - **Heartbeat**: o `log_tail` leva o progresso (`price_sync shopee run <run_id>: 12/50 ok=9 not_found=1 unavailable=1 error=1`), nunca segredo, corpo ou URL. `stop`/409/SIGTERM cancelam até a pausa e não chamam `complete`.
- **Parar**: SIGINT/SIGTERM mata o filho e sai sem `complete`; a lease devolve o job à fila.

### Bots (painel da aba Sistemas)

Na aba **Sistemas**, os bots ficam num painel logo **abaixo da lista de sistemas**, sempre à vista (não é uma aba própria). O foco desce da lista para o painel com `j` depois do último sistema (ou `Tab`) e volta com `k` no topo do painel (ou `Tab`); a barra de baixo mostra as teclas do painel focado. O funcionamento é o mesmo de antes. Com o painel fora de foco ele consulta a API a cada 30 s (a cada 3 s quando focado).

Aba nativa do `hub` para controlar os bots pela API admin do Laravel (`/api/admin/bot-projects`, `bots`, `bot-jobs`). Usa o mesmo formato de `bots.toml`: `base_url` + `admin_token` (ou env `BOT_ADMIN_TOKEN`; o token nunca é exibido).

**Ambientes.** O hub descobre em `~/.config/regolith/` o `bots.toml` (ambiente `local`) e todo `bots-<nome>.toml` (ambiente `<nome>`, ex.: `bots-prod.toml` = `prod`). Ao abrir, vale `prod` (se existir; senão o primeiro, normalmente `local`). Na aba, `E` (maiúsculo; `e` já enfileira echo) alterna o ambiente: recarrega a config, limpa seleção/listas e atualiza; a escolha só vive em memória. O cabeçalho mostra `ambiente: prod · bots.example.com`. `HUB_BOTS_CONFIG` fixa um único arquivo e vence a descoberta (sem alternância). Servidor fora do ar mostra `Sem conexão com <host> (o servidor está ligado?)` em vez do erro cru do curl.

**Login sem mexer em token.** `hub bots-login [ambiente]` (padrão `prod`) pede e-mail e senha (sem eco), faz `POST <base_url>/api/login` com `{"email","password","remember":true}` (corpo por stdin do curl; resposta `data.token`, Sanctum bearer, 30 dias com `remember`), confere que o usuário é admin (`GET /api/admin/bot-projects`; se a API recusar, mostra a mensagem dela e não grava nada) e grava `admin_token = "..."` em `bots-<ambiente>.toml` (atualiza a linha existente/comentada ou acrescenta; resto preservado; escrita atômica com permissão 0600). Nunca imprime senha nem token. Ambiente sem `admin_token` mostra esse comando na própria aba.

- **Projetos** (nome, nº de bots, nº ligados) → `Enter` entra → **bots do projeto** (nome, tipo, ligado/desligado, jobs pendentes). `Esc`/`h` volta.
- Nos bots: `Enter`/`espaço` liga/desliga (otimista; desfaz se o PATCH falhar), `J` lista os últimos jobs do bot, `e` enfileira um job `echo.test` (`{"msg":"oi"}`) — só para bot do tipo `echo`.
- Nos jobs: `Enter` mostra detalhe (`payload`, `result`, `error`, `log_tail`), `c` cancela (pede `y/n`).
- A linha "worker" é inferida: online se algum job `running` tem heartbeat recente (< 90 s), senão "sem atividade" — a API não tem endpoint de worker, então um worker ocioso não aparece. Atualiza a cada ~3 s só com a aba visível; erro de rede mantém os dados antigos e mostra o erro.
- Código: `src/bots_tab.rs` (estado, teclas e API, testável com transporte fake), `src/bots_ui.rs` (desenho). HTTP e config vêm do crate `bot-worker` (`lib`).

### Aba SSH

Os servidores que você acessa por SSH numa lista só. Enter abre o `ssh` **dentro do hub** (o shell remoto, o zsh do servidor, roda numa aba embutida, com o mesmo zoom das outras ferramentas) e fechar a conexão volta pra lista. Atalho: `R` de qualquer tela (ou `r` no Início); `hub ssh` já abre nela.

As conexões ficam em `~/.config/regolith/ssh.toml`, **fora do repositório** (ali moram nomes de servidores reais; `HUB_SSH_CONFIG` aponta outro arquivo). Uma seção por servidor, e os `args` vão para o `ssh` do jeito que estão (`~/` vira o seu home):

```toml
[meu-servidor]
name = "Meu servidor"
description = "usuario@host"
args = ["-o", "IdentitiesOnly=yes", "-i", "~/chave.pem", "usuario@host"]

[outro]
args = ["alias-do-ssh-config"]
```

Teclas: `j`/`k` move · `Enter` abre · `r` relê o arquivo · `s` vai para os Sistemas · `H` Início.

### Aba MR SMITH

O dashboard do **Claude Code**: um cartão por assunto (barra superior, contexto, fluxo, agentes, mapa, quick info, sessão, mudanças, modelo), lendo só os arquivos que os scripts de `~/.claude/scripts` gravam em `$XDG_RUNTIME_DIR/claude-sl/`. Cada agente do cartão **Agent Smith** leva um número (`#1`, `#2`, na ordem da lista: EMPRESA, PESSOAL, pane) e o id do pane. Mesma grade da WTF (`Tab`, `1-9`, `h/l` troca a sessão descrita, `n` troca de página, se houver mais de uma). `A` ou `hub agents` (`hub agentes`, `hub smith`) abrem direto nela. Layout padrão embutido (`docs/mr-smith.toml`); `~/.config/regolith/smith.toml` (`HUB_SMITH_CONFIG`) troca.

Futuro: agentes e modelos locais. A leitura de transcripts do Claude e do `opencode.db` da antiga aba AGENTES continua em `src/agents_src.rs` (compilada e testada, sem uso na tela).

## Tema

O hub segue o motor `theme`: lê `~/.config/theme/build/current/modo.toml` e recarrega sozinho quando `build/.active` muda. Sem o arquivo (ou no tema `classic`) usa cores embutidas; o `lazygit` e o `lazydocker` embutidos pegam o mesmo tema (`LG_CONFIG_FILE` / `~/.config/lazydocker`).

O motor em si é o crate **`crates/theme`** (binário `theme`): um port em Rust do motor Python original, **com a mesma CLI e os mesmos arquivos gerados** — `list`, `current`, `set`, `toggle`, `next`/`prev`, `build`, `preview`, `repair`, `sync`, `export nvim`. Paletas (`palettes/*.toml`) e templates (`templates/*.tmpl`) continuam no orbit, em `~/.config/theme` (ou `$THEME_ROOT`); `$WINHOME`, `THEME_NO_RELOAD` e `THEME_TMUX_SOCKET` funcionam como antes.

```bash
cargo build --release -p theme-engine
scripts/theme-golden.sh        # prova: a saída do Rust == a do Python, em todas as paletas e comandos
scripts/theme-bench.py         # mede Python x Rust (mesmos comandos, mundo falso)
```

Na máquina do autor (mediana de 20 execuções): iniciar 31,7 → 0,8 ms · `build` 40,6 → 2,1 ms · `preview` 37,6 → 1,8 ms · `set` completo 61,5 → 12,6 ms. O ganho vem quase todo de não subir o interpretador Python a cada chamada — o que importa para a prévia ao vivo e para o seletor do WezTerm.

`scripts/theme-golden.sh` monta dois mundos descartáveis (`HOME`/`WINHOME` falsos, sem recarga de tmux), roda os mesmos comandos no motor Python e no Rust e compara tudo com `diff -r` — `build/<tema>/` inteiro, e depois do `set` também os arquivos instalados fora dele (tema do oh-my-zsh, `.wezterm_theme.lua`, btop, htop, pgcli, bat, `.gitconfig`, `settings.json` do Claude Code…). O seu ambiente real nunca é tocado.

## Arquitetura

```mermaid
flowchart LR
  subgraph hub["hub (binário)"]
    UI["TUI ratatui<br/>abas · menu · teclas"]
  end
  UI --> services["crates/services<br/>start/stop/status por portas, logs"]
  UI --> dynamic["crates/dynamic<br/>manifestos → abas e ações"]
  UI --> term["crates/term<br/>PTY + vt100 → buffer ratatui"]
  UI --> modgpu["crates/mod-gpu<br/>telas Modo GPU / QWEN"]
  UI --> theme["crates/theme<br/>motor de temas (bin theme)"]
  UI --> worker["crates/bot-worker<br/>config + curl; bin hub-bot-worker"]
  term --> lg["lazygit"]
  term --> ld["lazydocker -f compose"]
  modgpu -- "pedidos (whitelist)" --> daemon[("nvlock-daemon.ps1<br/>Windows, elevado")]
  daemon --> lock["trava de clocks<br/>(nvlock.ps1 / tarefas)"]
```

| Caminho | Papel |
|---|---|
| `src/` | binário `hub`: abas, teclas, menu, desenho; `inspect.rs` infere repo/compose; `session.rs` cuida das sessões embutidas; `projects.rs` carrega as pastas de projetos |
| `crates/services` | registro de sistemas (`services.toml`): iniciar/parar/status/logs |
| `crates/dynamic` | manifestos de abas: executar, interpretar (`lines`/`tsv`/`json`) e rodar ações |
| `crates/term` | terminal embutido: `portable-pty`, `vt100`, renderizador e codificador de teclas |
| `crates/theme` | motor de temas (`theme`): paleta → templates → arquivos de cada ferramenta, estado, recarga de tmux/shells |
| `crates/bot-worker` | binário `hub-bot-worker` (worker da fila de jobs dos bots) e lib com config + HTTP via curl, usada também pelo painel Bots |
| `crates/mod-gpu` | telas Modo GPU / Modo QWEN (código herdado do antigo `modo-tui`) |
| `projects/` | um projeto de exemplo (`exemplo`); os de verdade ficam em `~/.config/regolith/projects` |
| `windows/` | daemon elevado, instalador e **rollback** |
| `engine/` | espelho do template/gerador do motor de temas |
| `backup/` | cópias originais das GUIs e da trava (só local, fora do git) |
| `scripts/` | `screenshots.sh` + `ansi2svg.py` (geram os PNGs deste README) |

## Segurança — a trava da GPU

Quando a placa precisa de clocks travados (ex.: um estado de ocioso instável), quem mantém a **trava** são tarefas agendadas do Windows (`NVIDIA-LockClocks-*` → `nvlock.ps1` + `nvlock.conf`). **O hub não a toca.**

- O TUI **nunca** roda `nvidia-smi -lgc/-rgc` nem escreve em `nvlock.conf`. As ações da aba GPU viram **pedidos** em `C:\ProgramData\modo\req`, que o daemon aplica por whitelist.
- Com o daemon offline ou em modo observador, as ações de GPU ficam **bloqueadas** (há testes para isso).
- `windows/nvlock-daemon.ps1` faz AUTO/TDR e aplica modos; `install-daemon.ps1` instala e `rollback-daemon.ps1` desfaz (o XML da tarefa original fica em `C:\ProgramData\modo-backup-NVIDIA-ModoGPU-Tray.xml`). Para testar o daemon sem tocar na GPU: `nvlock-daemon.ps1 -DryRun -Root <dir> -Conf <copia-do-conf>`; observador: `-ObserveOnly`.
- O código da lógica de GPU (`crates/mod-gpu/src/{gpu,nvidia.rs,winpath.rs}`) e `windows/` só mudam com revisão explícita e backup.
- Os comandos que o hub executa vêm **só dos arquivos de configuração** (`services.toml` / `tabs/`), nunca de entrada em tempo de execução.

## Desenvolvimento

```bash
cargo test --workspace        # services, dynamic, term, theme, mod-gpu e o binário

scripts/screenshots.sh        # regenera docs/screenshots/*.png (ambiente de demonstração descartável)
```

`screenshots.sh` cria repos git, projetos e uma stack compose (`nginx` + `redis`) fictícios em `/tmp/crater-demo`, dirige o hub num tmux com `HOME` falso e converte cada tela (`tmux capture-pane -e`) em SVG → PNG. Nada do seu `HOME` nem dos seus projetos entra nos prints; a aba QWEN fica de fora por padrão (`INCLUDE_QWEN=1` para incluir — ela mostra os perfis de modelo reais da máquina). Precisa de `tmux`, `lazygit`, `lazydocker`, `docker`, `python3` e `rsvg-convert`.

Para testar sem mexer no que está rodando: `HUB_TUI_PROJECTS=<pasta de teste>` e `HOME` falso (principalmente com o motor de temas).

## Linux nativo (Arch) e WSL

Dentro do WSL o `hub` mostra as abas MODO GPU / MODO QWEN (falam com o daemon Windows). Em Linux nativo elas não existem — nem as threads de polling —, `hub gpu` / `hub qwen` avisam e o motor `theme` grava o estado e os arquivos do WezTerm em `$HOME` (`$WINHOME` vazio = não definido). Detecção em `crates/theme/src/env.rs` (`WSL_DISTRO_NAME` ou `microsoft` no `osrelease`); `HUB_FORCE_NATIVE=1` / `HUB_FORCE_WSL=1` forçam um dos modos (testes).
