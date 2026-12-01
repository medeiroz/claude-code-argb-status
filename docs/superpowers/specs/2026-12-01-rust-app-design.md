# App em Rust: bandeja, serviço e hooks sem Node

Data: 2026-12-01 · Status: implementado (aprovado com "Sim, seguir"). Medido no build de release: 2,2 MB de memória
privada com o serviço e 2,5 MB com a bandeja (1,8 MB na coluna Memória do Gerenciador de Tarefas; 11 MB contando as
páginas compartilhadas), 0% de processador parado, evento de 60 MB lido em fluxo sem crescer.

## Intenção

Trocar o serviço em Node por um programa em Rust, na bandeja do Windows, para **gastar o mínimo de memória**
e deixar de depender do Node. O comportamento visível não muda: mesmos efeitos, regras, página de
configuração e plugin do SignalRGB.

Medições de 2026-12-01 (memória privada, parado): serviço em Node **29 MB** (65 MB no Gerenciador de
Tarefas); `mchose` em Rust 2 MB; `kalkan-monitor` em Rust com Slint 9 MB; servidor mínimo em Rust 0,8 MB.
Meta do app completo, a medir no fim: **até 4 MB privados parado**, sem temporizador acordando à toa.

## Objetivos

1. Um `argb-status.exe` com serviço (HTTP em `127.0.0.1:17918`, motor de regras, UDP para o SignalRGB) e
   ícone na bandeja.
2. Os hooks que hoje abrem processo (abertura da sessão e cada mensagem) chamam o próprio `.exe`.
3. Mesmo contrato HTTP e mesmos arquivos de dados: a página atual e o `config.json` continuam valendo.
4. Instalador, CI e releases como no `mchose-v9-pro-audio-switcher`.

## Fora do escopo

Auto atualização (atualiza-se instalando por cima). Janela própria em Slint: a
configuração continua sendo a página no navegador. Linux e macOS. Assinatura digital.

## Abordagens consideradas

| Abordagem | Troca |
|---|---|
| **Um `.exe` com bandeja e serviço, página no navegador** (escolhida) | Menor memória; nada de Slint; reaproveita a página pronta |
| Janela própria em Slint, como o `mchose` | Visual nativo; mais código, mais memória e duas interfaces para manter |
| Só trocar o serviço, sem bandeja nem instalador | Menos trabalho; mantém "o serviço só liga no primeiro evento" e a instalação por script |

## Decisões

- **Contrato HTTP idêntico** ao de Node: `GET /`, `/health`, `/state`, `/config`; `PUT /config` com
  `if-match`; `POST /event`, `/hook`, `/test`, `/shutdown`. Mesmas verificações de `Host`, `Origin` e
  `Content-Type`; mesmos textos de erro em português; `BOM` no `config.json` é ignorado. `/health` informa
  o programa em execução (`"runtime": "rust"`).
- **`/hook` nunca falha para o Claude Code:** lê o corpo inteiro (descartando o que passar de 64 MB) e responde
  sempre 204 vazio. Um erro viraria aviso de hook na conversa.
- **Sem temporizadores parado:** o relógio das luzes (40 ms) só existe enquanto algo toca; a configuração editada
  à mão é conferida quando chega um evento ou uma requisição, não por um relógio.
- **Dados em `%USERPROFILE%\.argb-status`** (`config.json`, `seen.json`, `app.log`): o que já existe continua
  valendo.
- **Linha de comando:** sem argumento ou `--tray` abre a bandeja e o serviço; `hook` entrega o evento lido da
  entrada padrão; `setup` e `unsetup` registram e removem os plugins (Claude Code e SignalRGB).
- **Entrega do hook:** tenta o serviço; se estiver parado, inicia o app (fora do grupo de processos do Claude
  Code, se o Windows permitir) e tenta de novo por até 2 s. Nunca escreve nada e sempre sai com 0.
- **Se o ícone da bandeja não puder ser criado** (sem área de trabalho), o serviço segue sem ele.
- **Um app por vez:** exclusão mútua do Windows. Na partida, se o serviço em Node ainda estiver na porta,
  o app pede `POST /shutdown` a ele e assume a porta.
- **"Sair" na bandeja** encerra o app; ele volta na próxima sessão ou mensagem do Claude Code. Para silenciar de
  vez, desligar "Avisos ligados" na página. (Decisão minha, a confirmar.)
- **Iniciar com o Windows:** valor em `HKCU\...\Run` com `--tray`, no mesmo interruptor do Gerenciador de
  Tarefas, ligado na primeira execução, como no `mchose`.
- **Plugin do Claude Code:** `hooks.json` leva o caminho absoluto do `.exe`, escrito por `setup`. Eventos
  frequentes continuam indo por HTTP direto ao serviço. Se o comando `claude` não estiver no `PATH`, `setup`
  registra o aviso no log e segue; o README explica o comando manual.
- **Versão:** `0.4.x` (o plugin vai a `0.4.0`); releases `v<major.minor>.<n>` como no `mchose`.

## Estrutura

```
Cargo.toml  build.rs  assets/app.ico  .cargo/config.toml (local, fora do Git)
src/lib.rs  main.rs
src/config.rs rules.rs engine.rs frame.rs summarize.rs seen.rs projects.rs   (núcleo, sem E/S de sistema)
src/server.rs  hookcmd.rs  setup.rs  log.rs
src/win/{autostart,instance,tray,shell}.rs
web/index.html        (embutida no .exe)
plugin/               (plugin do Claude Code: hooks.json modelo, skill, README)
signalrgb/            (plugin do SignalRGB, embutido no .exe)
installer/{setup.iss,build.ps1,test.ps1}  .github/workflows/{ci,release}.yml
```

## Verificação

- Os 122 testes de comportamento de Node passam para Rust com os **mesmos nomes**; a lista de nomes prova a
  cobertura. Acréscimos: corpo de 2 MB e de 70 MB no `/hook` (resposta 204, sem reset), hook iniciando o
  serviço, instância única.
- Antes do porte inteiro, três riscos provados com o Claude Code real e a API imitada: um `.exe` de subsistema
  Windows lê a entrada, sai com 0 e não escreve nada; o processo que ele inicia sobrevive; o corpo grande no
  `/hook` não vira erro.
- Medição de memória e processador do app instalado, comparada à meta.
- Instalador testado como no `mchose` (instalar, atualizar, desinstalar).

## Migração

1. Marco 1: núcleo, servidor, hook e bandeja; instalado por `setup`; medido; relatório ao usuário.
2. Marco 2: instalador, CI e release.
3. Só depois de verificado, sai o código em Node (o `plugin-signalrgb.test.mjs` fica, com a função `encode`
   dentro do teste) e `~/.argb-status/app` pode ser apagado. Sessões do Claude Code abertas antes da troca
   mostram erro de hook até serem reabertas.
4. Nenhum `push` sem pedido: a release do `mchose` publica a cada `push` na `main`.

## A critério de quem implementa

Organização interna dos módulos, desenho do ícone, bibliotecas de acesso ao Windows, formato do log.
