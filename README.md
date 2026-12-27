# HomePulse

**Monitor ultraleve de homelab Debian com alertas inteligentes, painel web embutido e experiência *wrist-first* em Android + Wear OS via Tailscale.**

[![Agent CI](https://github.com/giulianolagni/homepulse/actions/workflows/agent-ci.yml/badge.svg)](https://github.com/giulianolagni/homepulse/actions/workflows/agent-ci.yml)
[![Android CI](https://github.com/giulianolagni/homepulse/actions/workflows/android-ci.yml/badge.svg)](https://github.com/giulianolagni/homepulse/actions/workflows/android-ci.yml)
![Versão](https://img.shields.io/badge/vers%C3%A3o-v0.1.0-blue)
![Rust](https://img.shields.io/badge/agente-Rust-orange?logo=rust)
![Android e Wear OS](https://img.shields.io/badge/apps-Android%20%7C%20Wear%20OS-3DDC84?logo=android&logoColor=white)
[![Licença MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-green)](LICENSE)

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/giulianochiochetta)

## Visão geral

O HomePulse acompanha a saúde de um servidor doméstico e leva o que importa para o celular e o pulso.

- **Um único binário Rust**, com a interface web embutida. Sem Prometheus, sem Grafana.
- **Histórico em SQLite (WAL)** com retenção circular: amostras completas por 48 h e agregados de 1 minuto por 30 dias (configurável).
- **Coleta:** CPU, carga, RAM, swap, rede, temperaturas, partições, SMART (opcional), containers Docker, sondas HTTP/TCP, unidades systemd e Tailscale.
- **Alertas** com limiar de aviso e crítico, tempo mínimo de duração, *cooldown* e silenciamento (*snooze*).
- **Ações em lista de permissão:** reiniciar container, Wake-on-LAN e rodar sondas. Não existe execução de comando arbitrário. Cada tentativa é auditada, e containers protegidos não podem ser reiniciados.
- **Tokens separados:** `read_token` só lê; `action_token` também silencia alertas e executa ações.
- **Os tokens nunca saem do celular para o relógio.** O relógio recebe apenas um resumo e envia pedidos, que o celular executa.

## Arquitetura

```mermaid
flowchart LR
    subgraph Debian["Servidor Debian"]
        Agent["homepulse-agent<br/>127.0.0.1:7373<br/>API v1 + Web UI"]
        DB[("SQLite WAL")]
        Sys["/proc, /sys, smartctl,<br/>systemctl, tailscale"]
        RO["socket-proxy<br/>leitura :2375"]
        RW["socket-proxy<br/>ações :2376"]
        Sock["docker.sock"]
        Serve["tailscale serve<br/>HTTPS"]
        Agent --- DB
        Sys --> Agent
        Agent --> RO --> Sock
        Agent --> RW --> Sock
        Serve --> Agent
    end
    subgraph Phone["Celular (:mobile)"]
        App["App Compose, widget,<br/>notificações<br/>(guarda os tokens)"]
    end
    subgraph Watch["Relógio (:wear)"]
        Wear["App, Tile e Complication<br/>(sem tokens)"]
    end
    App -- "HTTPS na tailnet" --> Serve
    App <-- "Wearable Data Layer" --> Wear
```

| Pasta | Conteúdo |
|---|---|
| `agent/` | Agente Rust e Web UI (`agent/web/`) |
| `android/` | Módulos `:shared`, `:mobile` e `:wear` |
| `deploy/` | Unidade systemd, Dockerfile e Compose |

## Início rápido em modo mock (Windows ou Linux)

Não precisa de Linux, Docker nem configuração: os dados são simulados e as ações não têm efeito real. É necessário Rust 1.82 ou mais novo (recomendado instalar via [rustup](https://rustup.rs)).

```bash
cd agent
cargo run -- --mock
```

Abra <http://127.0.0.1:7373> e use um dos tokens:

| Escopo | Token mock |
|---|---|
| Leitura | `mock-read-token` |
| Ações | `mock-action-token` |

```bash
curl http://127.0.0.1:7373/api/v1/health
curl -H "Authorization: Bearer mock-read-token" http://127.0.0.1:7373/api/v1/snapshot
```

No PowerShell, use `curl.exe` em vez de `curl`.

Para gerar tokens seguros para uso real:

```bash
cargo run -- --gen-token
```

A saída é um bloco `[auth]` pronto para colar no arquivo de configuração.

## Instalação no Debian com systemd (método principal)

### 1. Compilar e instalar

No próprio servidor, com `build-essential` e Rust (rustup) instalados, a partir da raiz do repositório:

```bash
(cd agent && cargo build --release --locked)

sudo useradd --system --home-dir /var/lib/homepulse --shell /usr/sbin/nologin homepulse
sudo install -m 0755 agent/target/release/homepulse-agent /usr/local/bin/homepulse-agent
sudo install -d -o root -g homepulse -m 0750 /etc/homepulse
sudo install -o root -g homepulse -m 0640 agent/homepulse.example.toml /etc/homepulse/homepulse.toml
sudo install -m 0644 deploy/systemd/homepulse-agent.service /etc/systemd/system/
```

### 2. Configurar

Gere os tokens com `homepulse-agent --gen-token` e edite `/etc/homepulse/homepulse.toml`:

```toml
[server]
bind = "127.0.0.1:7373"
host_name = "homelab"

[auth]
read_token = "cole-o-token-gerado"
action_token = "cole-o-outro-token-gerado"

[storage]
path = "/var/lib/homepulse/homepulse.db"
```

Revise também o restante do [arquivo de exemplo](agent/homepulse.example.toml), porque ele traz valores ilustrativos:

- `[[probes]]`, `[alerts.container_stopped] watch`, `[[actions]]` e `[[wol]]` devem refletir o seu servidor;
- `[collectors.smart]`, `[collectors.tailscale]` e `[collectors.systemd]` vêm desligados ou vazios;
- sem Docker, use `enabled = false` em `[docker]`.

Chaves desconhecidas são rejeitadas, então um erro de digitação impede a partida em vez de ser ignorado.

### 3. Docker (opcional)

O agente nunca acessa o `docker.sock`: ele fala com o `docker-socket-proxy`. Os endereços padrão (`:2375` e `:2376` em `127.0.0.1`) já correspondem ao Compose deste repositório:

```bash
cd deploy/docker
# somente leitura
docker compose up -d docker-socket-proxy-ro
# leitura + reinício de containers
docker compose --profile actions up -d docker-socket-proxy-ro docker-socket-proxy-rw
```

Adicione os proxies aos containers protegidos (a comparação é pelo nome exato):

```toml
[docker]
protected_containers = ["caddy", "traefik", "docker-socket-proxy-ro", "docker-socket-proxy-rw"]
```

> [!WARNING]
> O proxy de ações, como está no Compose (`CONTAINERS=1` + `POST=1`), permite mais que reiniciar: permite **criar containers**, o que equivale a root no servidor. Qualquer usuário local alcança a porta 2376. Se não precisa reiniciar containers pelo app, não ative o perfil `actions`. Há uma alternativa mais restrita (`CONTAINERS=0`) comentada no Compose.

Para conferir as permissões depois de subir os proxies:

```bash
curl -i -X POST http://127.0.0.1:2375/containers/nao-existe/restart  # esperado: 403
curl -i -X POST http://127.0.0.1:2376/containers/nao-existe/restart  # esperado: 404
```

### 4. Iniciar e expor na tailnet

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now homepulse-agent
journalctl -u homepulse-agent -f

sudo tailscale serve --bg 7373
```

O `tailscale serve` publica `https://<servidor>.<sua-tailnet>.ts.net` apenas dentro da tailnet (requer MagicDNS e certificados HTTPS ativados). Mantenha o `bind` em `127.0.0.1` e não use `tailscale funnel`, que exporia o serviço à internet.

Para SMART, o agente precisa de permissões extras: veja as instruções no topo de [`homepulse-agent.service`](deploy/systemd/homepulse-agent.service). Uma regra de `sudoers` não funciona.

## Alternativa: Docker Compose ou Dockge

O passo a passo está no topo de [`deploy/docker/docker-compose.yml`](deploy/docker/docker-compose.yml). Para gerar os tokens sem instalar o Rust, use a própria imagem:

```bash
cd deploy/docker
docker compose build homepulse-agent
docker run --rm homepulse-agent:local --gen-token
```

Dentro do container, a configuração precisa mudar:

```toml
[server]
bind = "0.0.0.0:7373"   # a porta continua publicada só em 127.0.0.1 no host

[auth]
read_token = "cole-o-token-gerado"
action_token = "cole-o-outro-token-gerado"

[storage]
path = "/var/lib/homepulse/homepulse.db"

[docker]
read_url = "http://docker-socket-proxy-ro:2375"
action_url = "http://docker-socket-proxy-rw:2375"
protected_containers = ["caddy", "traefik", "homepulse-agent", "docker-socket-proxy-ro", "docker-socket-proxy-rw"]
```

Depois, ainda em `deploy/docker/`:

```bash
docker compose up -d --build                     # só monitoramento
docker compose --profile actions up -d --build   # com reinício de containers
```

A imagem é compilada a partir do repositório (não há imagem publicada). No Dockge, mantenha o repositório clonado e ajuste `build.context` para o caminho dele, ou compile antes a imagem `homepulse-agent:local` e remova o bloco `build`.

Limitações em container: rede e discos são os vistos pelo container; não há SMART, unidades systemd nem verificação do Tailscale; o Wake-on-LAN não atravessa a rede *bridge*; e `127.0.0.1` nas sondas aponta para o próprio container. Para monitorar o host por completo, use o systemd.

## Apps Android e Wear OS

### Pré-requisitos

- JDK 17
- Android SDK 35 (defina `ANDROID_HOME` ou `sdk.dir` em `android/local.properties`)
- `adb` (Android platform-tools)
- Celular com Android 8.0+ (API 26) e relógio com Wear OS 3+ (API 30)

### Compilar

```bash
cd android
./gradlew :mobile:assembleDebug :wear:assembleDebug
```

No Windows, use `.\gradlew.bat`. Os APKs ficam em:

- `android/mobile/build/outputs/apk/debug/mobile-debug.apk`
- `android/wear/build/outputs/apk/debug/wear-debug.apk`

### Assinatura compartilhada

O celular e o relógio só conversam se os dois APKs tiverem o **mesmo `applicationId` e a mesma assinatura**. Em *debug*, compile os dois na mesma máquina. Para usar uma chave própria, crie `android/keystore.properties` (ignorado pelo Git):

```properties
storeFile=homepulse.jks
storePassword=...
keyAlias=homepulse
keyPassword=...
# opcional: assina também os APKs debug com esta chave
signDebug=true
```

`storeFile` é relativo a `android/`. Como alternativa, use as variáveis de ambiente `KEYSTORE_PATH`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`, `KEY_PASSWORD` e, opcionalmente, `SIGN_DEBUG`. Sem a configuração completa, o *release* é assinado com a chave de *debug*.

### Testar o celular contra o modo mock

Com o agente rodando com `--mock` no computador e o celular ligado por USB (depuração USB ativada):

```bash
adb reverse tcp:7373 tcp:7373
```

No app, abra **Configurações**, toque em **Preencher Mock Local** e em **Salvar**. HTTP sem TLS só é aceito para `127.0.0.1`, `localhost` e `10.0.2.2` (emulador); para o servidor real, use a URL HTTPS do `tailscale serve`.

### Instalar no celular

A partir de `android/`:

```bash
adb install -r mobile/build/outputs/apk/debug/mobile-debug.apk
```

### Instalar no Galaxy Watch via ADB Wi-Fi

1. No relógio, em **Configurações > Sobre o relógio > Informações de software**, toque várias vezes na versão do software até ativar o modo desenvolvedor.
2. Em **Opções do desenvolvedor**, ative **Depuração ADB** e **Depuração sem fio**. O relógio e o computador precisam estar na mesma rede Wi-Fi.
3. Toque em **Parear novo dispositivo** e anote o IP, a porta e o código.
4. No computador, a partir de `android/`:

```bash
adb pair IP:PORTA_DE_PAREAMENTO        # informe o código
adb connect IP:PORTA_DE_CONEXAO        # a porta da tela "Depuração sem fio" (é outra)
adb devices
adb -s IP:PORTA_DE_CONEXAO install -r wear/build/outputs/apk/debug/wear-debug.apk
```

Com celular e relógio conectados ao mesmo tempo, use sempre `-s <serial>`.

### O que há no celular

Painel com métricas e histórico, alertas, ações com confirmação, widget Glance e notificações para alertas críticos e servidor inacessível. A sincronização em segundo plano roda a cada 15 minutos, aproximadamente (limite do WorkManager): **não é notificação push instantânea**.

### O que há no pulso

- **Resumo** em tema AMOLED
- **Alertas**, com *snooze* de 15 min ou 1 h
- **Ações** com *hold-to-confirm* (segure por 1,5 s) e resposta háptica
- **Tile** com o resumo do servidor
- **Complication** nos formatos `SHORT_TEXT` e `RANGED_VALUE`

O relógio depende do celular: é ele que fala com o servidor.

## API REST v1 e SSE

Autenticação: `Authorization: Bearer <token>`. Apenas `/health` é público.

| Método | Rota | Token | Descrição |
|---|---|---|---|
| GET | `/api/v1/health` | nenhum | Status, versão, modo mock e *uptime* do agente |
| GET | `/api/v1/snapshot` | leitura | Estado atual completo |
| GET | `/api/v1/history?window=1h\|24h\|7d` | leitura | Série histórica (padrão `1h`) |
| GET | `/api/v1/alerts` | leitura | Alertas ativos e recentes |
| POST | `/api/v1/alerts/{id}/snooze` | ações | Corpo `{"duration":"15m"}`, `"1h"` ou `"8h"` |
| GET | `/api/v1/actions` | leitura | Ações disponíveis |
| POST | `/api/v1/actions/{id}` | ações | Cabeçalho `X-Action-Nonce` obrigatório; corpo opcional `{"source":"web"\|"mobile"\|"wear"}` |
| GET | `/api/v1/stream` | leitura | SSE com os eventos `snapshot` e `alert` |

O `action_token` também vale para todas as rotas de leitura.

```bash
curl -X POST http://127.0.0.1:7373/api/v1/actions/run_probes_now \
  -H "Authorization: Bearer mock-action-token" \
  -H "X-Action-Nonce: teste-001"
```

- Repetir o mesmo *nonce* devolve o primeiro resultado sem executar de novo.
- Uma ação despachada que falha responde `200` com `"ok": false`.
- *Cooldown* responde `429` com `Retry-After`; container protegido, `403`.

**Unidades:** `net_rx_bps` e `net_tx_bps` são em **bit/s**; campos `*_pct` em %; temperaturas em °C; `*_epoch` em segundos Unix; `ram_*_mb` em MiB; `used_gb` e `total_gb` em GiB.

## O que foi testado vs. o que requer hardware real

**Verificado em build local (Windows), sem dispositivos**

- Testes unitários de `:shared` e geração do APK *debug* do celular, já com o código atual
- Testes unitários de `:mobile` e `:wear`, lint sem erros (com avisos) e APK *debug* do relógio, executados **antes da última alteração em `:shared`** e ainda não repetidos

**Coberto pelo GitHub Actions** (o resultado atual está nos badges acima)

- Agente Rust em Ubuntu e Windows: `fmt`, `clippy`, testes unitários e de integração em modo mock, incluindo a Web UI em `/`
- Build da imagem Docker no Ubuntu (a imagem não é executada nem publicada)
- Testes, lint e build dos módulos Android

**Ainda não validado em hardware ou ambiente real**

- Coletores Linux em um Debian real: `/sys/class/thermal`, `hwmon`, `smartctl -j`, `systemctl` e `tailscale status`
- A unidade systemd, incluindo o endurecimento e o *drop-in* de SMART
- Docker Compose e `docker-socket-proxy` em produção, inclusive as permissões de reinício
- HTTPS real com `tailscale serve`
- Widget Glance e notificações em um Galaxy S24
- Tile, Complication, Data Layer e háptico em um Galaxy Watch físico

## Licença e apoio

Distribuído sob a licença [MIT](LICENSE). Se o HomePulse for útil para você, considere apoiar o projeto:

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/giulianochiochetta)
