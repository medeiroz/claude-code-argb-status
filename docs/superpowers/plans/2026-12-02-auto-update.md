# Atualização automática pelo GitHub — plano de implementação

> **Para quem executa:** use superpowers:subagent-driven-development. Os passos usam caixas `- [ ]`.

**Objetivo:** o programa descobre sozinho a release nova no GitHub e a instala (sem perguntar, ou depois de
perguntar), sem pôr thread, TLS nem polling na bandeja.

**Arquitetura:** igual à do `mchose-v9-pro-audio-switcher` (`C:\Users\Medeiroz\code-win\mchose-v9-pro-audio-switcher`, pasta
`src/update/`, `src/win/{http,hash,timer}.rs` e o spec `docs/superpowers/specs/2026-12-01-auto-updater-design.md`):
a bandeja ganha só um *waitable timer*; ao disparar abre um processo curto `argb-status --update`, que consulta
`releases/latest` pelo WinHTTP, confere o SHA-256 e roda o instalador do Inno Setup em silêncio com `/RELAUNCH=1`.
**Esse código é a referência: porte-o e adapte, não reescreva do zero.**

**Stack:** Rust (`windows` 0.62, sem crate nova de rede), Inno Setup 6, GitHub Actions.

**Spec:** o do mchose acima, mais as adaptações desta seção.

## Adaptações em relação ao mchose

Nosso app não tem Slint: a janela de configuração é a página `web/index.html`, servida pelo `tiny_http`.

| mchose | aqui |
|---|---|
| `settings.json` (`check_updates`, `auto_update`) | `update-options.json` em `Settings.home` (`%USERPROFILE%\.argb-status`): `{"checkUpdates":true,"autoUpdate":true}`. Arquivo à parte porque `config.json` é validado a fundo e `app.json` é reescrito inteiro pelo `first_run` |
| `update.json` (estado) | `update-state.json` em `home`: `{"lastCheck":0,"failures":0,"failuresDay":0}` (camelCase, como o resto dos nossos JSON). Dois arquivos, dois escritores (serviço grava opções, `--update` grava estado) |
| popup e janela do Slint | `MessageBoxW` (Sim/Não). Sem barra de progresso: o download dura poucos segundos |
| botões na janela Slint | duas caixas e um botão "Verificar agora" na aba **Ajustes** de `web/index.html`, mais a versão |
| `SETTINGS_CHANGED` | um `Event` (`win::instance::Event`) que o servidor aciona ao salvar as opções e que a bandeja espera junto com os outros handles |
| `Store` | funções `load`/`save` em `update/options.rs` |
| instalador `MchoseAudioSwitcher-Setup-<v>.exe` | `ClaudeCodeArgbStatus-Setup-<v>.exe`; repositório `medeiroz/claude-code-argb-status` |
| `MCHOSE_UPDATE_CURRENT` (só debug) | `ARGB_STATUS_UPDATE_CURRENT` (só debug) |
| mensagens de erro localizadas | erros da camada Windows em inglês (vão para `app.log`); só o que a pessoa lê (MessageBox) entra em `i18n.rs` |

Padrão: `checkUpdates` **ligada** e `autoUpdate` **ligada** (como no mchose). Sem `APP_VERSION` (build local) o
atualizador não faz nada.

## Restrições globais

- A bandeja não ganha thread, polling nem TLS; `winhttp.dll` e `bcrypt.dll` carregadas sob demanda
  (`/DELAYLOAD` no `build.rs`, só com MSVC).
- No máximo uma consulta por dia; falha de rede tenta de novo 1 h depois, até 3 vezes por dia (`MAX_FAILURES = 3`).
  Primeira consulta 5 min após abrir; o timer repete a cada `DAY + 10 min`.
- Nunca instalar sem conferir tamanho e SHA-256. URL só `https://github.com/medeiroz/claude-code-argb-status/releases/download/<tag>/<asset>`.
  Sem `digest`: não instala sozinho, oferece abrir a página da release.
- O `--update` toma um mutex próprio (`Local\ClaudeCodeArgbStatus.Update`), nunca dois ao mesmo tempo.
- Instalador roda destacado com `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /RELAUNCH=1`.
- Textos de interface em português e inglês, via `i18n::Texts` (falta de uma língua não compila).
- `cargo clippy --locked --all-targets -- -D warnings` e `cargo test --locked` passam. Teste primeiro.
- Nenhum `push` e nenhuma tag: quem integra e publica é o coordenador.
- Esta máquina usa o toolchain `x86_64-pc-windows-gnu`; o `.cargo/config.toml` (ignorado pelo git) tem os caminhos de
  `dlltool`/`windres`/`ar`. **Copie `C:/Users/Medeiroz/code-win/claude-code-argb-status/.cargo` para o seu worktree antes do primeiro `cargo`.**
  Localmente o `/DELAYLOAD` não vale (só MSVC): quem confere o delay-load é o passo de CI.
- Plataforma: `release`, `schedule` e `options` são neutros; `install`, `popup`, `launcher`, `run*` e tudo que usa `win::` ficam atrás de `#[cfg(windows)]` (o `app.rs` tem caminho não-Windows).

## Foco da revisão (o que o spec não diz mas costuma quebrar)

1. `update-options.json` ou `update-state.json` ausente, vazio ou corrompido → padrões, sem pânico (teste em `options.rs`).
2. Relógio do PC no passado em relação a `lastCheck` → conta como vencido (teste em `schedule.rs`).
3. `tag_name` fora de `X.Y.Z`, asset de outro nome ou URL fora do prefixo → nenhuma atualização (testes em `release.rs`).
4. `--update` chamado com a bandeja parada, ou duas vezes ao mesmo tempo → o segundo sai com 0 sem fazer nada.
5. `PUT /update` com corpo que não é objeto, ou campos que não são booleanos → 400, nada gravado (teste em `tests/server.rs`).

---

## Onda 1 (três tarefas em paralelo, cada uma em seu worktree; arquivos disjuntos)

### Tarefa 1: lógica pura da atualização

**Arquivos:**
- Criar: `src/update/mod.rs`, `src/update/release.rs`, `src/update/schedule.rs`, `src/update/options.rs`
- Modificar: `src/lib.rs` (`pub mod update;`)

**Interfaces — produz (as outras tarefas dependem destes nomes):**
- `update::EXIT_RETRY: i32 = 2` (código de saída do `--update` que pede nova tentativa em 1 h).
- `update::release`: `RELEASE_API`, `DOWNLOAD_PREFIX`, `struct Version(pub u32,pub u32,pub u32)` (`Ord`, `Copy`, `Display`, `Version::parse(&str)->Option<Version>` aceitando `v1.2.3`/`1.2.3`),
  `current() -> Option<Version>` (de `option_env!("APP_VERSION")`),
  `struct Release { version: Version, url: String, size: u64, sha256: Option<[u8;32]> }` (`Clone, Debug, PartialEq, Eq`),
  `parse_release(&[u8]) -> anyhow::Result<Option<Release>>`, asset esperado `ClaudeCodeArgbStatus-Setup-{version}.exe`, `release_page_url(&Release) -> String`
  (`https://github.com/medeiroz/claude-code-argb-status/releases/tag/v{version}`).
- `update::schedule`: `DAY: u64 = 86_400`, `MAX_FAILURES: u8 = 3`, `unix_now() -> u64`,
  `struct State { last_check: u64, failures: u8, failures_day: u64 }` (serde `rename_all = "camelCase"`, `default`),
  métodos `due(&self, now)`, `checked(&mut self, now)`, `failed(&mut self, now) -> bool` — mesma semântica do mchose.
- `update::options`: `struct Options { check_updates: bool, auto_update: bool }` (camelCase, `Default` = ambas `true`),
  `load_options(home: &Path) -> Options`, `save_options(home: &Path, &Options) -> anyhow::Result<()>`,
  `load_state(home: &Path) -> State`, `save_state(home: &Path, &State) -> anyhow::Result<()>`; gravação via arquivo temporário + `rename`.

- [ ] **Passo 1: portar os testes** de `C:\Users\Medeiroz\code-win\mchose-v9-pro-audio-switcher\src/update/{release,schedule}.rs` (mesmos nomes, adaptando nome do asset/repositório) e escrever os de `options.rs`: arquivo ausente, `""`, `"{"`, `"null"`, `{"checkUpdates":"sim"}` → `Options::default()`; ida e volta de `save`/`load`; `{}` carrega padrões; mesmo para `State`. Rodar `cargo test --lib update` → falha.
- [ ] **Passo 2: implementar** os módulos acima (copiar a lógica do mchose, trocando snake_case por camelCase no serde). `cargo test --lib update` passa.
- [ ] **Passo 3: `cargo clippy --locked --all-targets -- -D warnings`** limpo. Commit `feat(update): versao, release, agenda e opcoes`.

### Tarefa 2: camada Windows (HTTP, hash, timer)

**Arquivos:**
- Criar: `src/win/http.rs`, `src/win/hash.rs`, `src/win/timer.rs`
- Modificar: `src/win/mod.rs` (declarar os três), `Cargo.toml` (features do `windows`: `Win32_Networking_WinHttp`, `Win32_Security_Cryptography` e o que faltar), `build.rs` (função `delay_load()` do mchose, chamada em `main`)

**Interfaces — produz:**
- `win::timer::WaitableTimer { new() -> Result<Self>, arm(&self, Duration) -> Result<()>, cancel(&self), raw(&self) -> HANDLE, wait_ms(&self, u32) -> bool }`.
- `win::hash::sha256_file(&Path) -> Result<[u8;32]>` (BCrypt, bloco de 64 KiB).
- `win::http::get(url: &str, max_bytes: usize) -> Result<Vec<u8>>` e `win::http::download(url: &str, dest: &Path, progress: &mut dyn FnMut(u64,u64)) -> Result<()>`.
  User-Agent `argb-status/<APP_VERSION|dev>`; só `https://host/caminho`; tempos limite de 10/10/30/30 s; segue redirecionamento (os assets do GitHub redirecionam).

- [ ] **Passo 1: portar** `timer.rs`, `hash.rs` e `http.rs` do mchose com os testes (vetores SHA-256 conhecidos: vazio, `abc`, arquivo de vários blocos; timer dispara uma vez / cancela / rearma; `split_url` rejeita `http://`, porta, usuário, sem caminho). Trocar `i18n::current().x` por mensagens em inglês via `anyhow::Context`.
- [ ] **Passo 2: `build.rs`** — acrescentar `delay_load()` (`delayimp`, `/DELAYLOAD:winhttp.dll`, `/DELAYLOAD:bcrypt.dll`, só `windows`+`msvc`).
- [ ] **Passo 3: teste de rede real, marcado `#[ignore]`**: `http::get("https://api.github.com/repos/medeiroz/claude-code-argb-status/releases/latest", 1 MiB)` devolve JSON com `tag_name`. Rodar uma vez com `cargo test -- --ignored` e dizer o resultado. O `/DELAYLOAD` não é verificável aqui (toolchain GNU): só o passo de CI da Tarefa 3 o confere.
- [ ] **Passo 4: `cargo test --locked` e clippy limpos.** Commit `feat(win): http, sha-256 e timer sem thread`.

### Tarefa 3: instalador, testes do instalador, workflow e README

**Arquivos:**
- Modificar: `installer/setup.iss`, `installer/test.ps1`, `.github/workflows/release.yml`, `README.md`, `README.pt-BR.md`

- [ ] **Passo 1: `setup.iss`** — entrada nova em `[Run]`: `Filename: "{app}\{#ExeName}"; Parameters: "--tray"; Flags: nowait; Check: Relaunching`, função `Relaunching` lendo `{param:RELAUNCH|0}` = `1` (veja `C:\Users\Medeiroz\code-win\mchose-v9-pro-audio-switcher\installer/setup.iss`). A entrada existente (`skipifsilent`) não muda.
- [ ] **Passo 2: `test.ps1`** — param `-Extra` em `Install-App` e o cenário "silent upgrade with /RELAUNCH=1" do mchose (app rodando é fechado e um processo novo aparece em até 15 s; sem `/RELAUNCH`, continua fechado). Respeitar `ARGB_STATUS_HOME`/portas já usados.
- [ ] **Passo 3: `release.yml`** — passo "Check the delay-load" do mchose (`continue-on-error`, só avisa) com `target\release\argb-status.exe`; DLLs `winhttp.dll` e `bcrypt.dll`.
- [ ] **Passo 4: READMEs** (inglês e pt-BR, mesma estrutura) — seção curta "Updates": consulta diária ao GitHub, as duas opções na aba Ajustes, SHA-256, instalador sem assinatura, arquivos `update-options.json`/`update-state.json`, `app.log`. Atualizar a linha de "Footprint" só se algum número mudar (não medir ainda).
- [ ] **Passo 5:** `pwsh -NoProfile -Command "[scriptblock]::Create((Get-Content installer/test.ps1 -Raw)) | Out-Null"` para checar a sintaxe; commit `ci(installer): reabre o app apos atualizacao silenciosa`.

---

## Onda 2 (depois de integrar a onda 1; duas tarefas em paralelo, worktrees novos)

### Tarefa 4: o processo `--update`

**Arquivos:**
- Criar: `src/update/install.rs`, `src/update/popup.rs`
- Modificar: `src/update/mod.rs` (declarar os módulos, `run()`, `run_now()`), `src/i18n.rs` (textos novos nos dois idiomas), `src/main.rs` (`Some("--update")`), `src/win/instance.rs` (constante `UPDATE_MUTEX = r"Local\ClaudeCodeArgbStatus.Update"`)

**Interfaces — consome:** tudo da Tarefa 1 e `win::{http,hash}` da Tarefa 2. **Produz:** `update::run() -> anyhow::Result<i32>` (consulta diária, respeita opções e agenda) e `update::run_now() -> anyhow::Result<i32>` (botão "Verificar agora": ignora agenda e `checkUpdates`, nunca instala sem perguntar, sempre responde com MessageBox); `update::can_check() -> bool`; `update::install::{installer_path, verify, clean_leftovers, install(&Release, progress)}`; `popup::{offer(&Release, current: Version) -> Offer, show_message(&str)}` com `enum Offer { Install, Later, OpenPage }`.

- [ ] **Passo 1: testes primeiro**, portados de `mod.rs`/`install.rs` do mchose: `should_check` (build local, opção desligada, dia não vencido), `newer`, `manual_outcome`, `exit_code_after_failure`, `verify` (tamanho zero/errado, hash errado, sem hash), `clean_leftovers` (só apaga `ClaudeCodeArgbStatus-Setup-*.exe`). Falham.
- [ ] **Passo 2: implementar** `install.rs` (PREFIX `ClaudeCodeArgbStatus-Setup-`, `MAX_SIZE` 64 MiB, `INSTALLER_ARGS`, `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP`) e `mod.rs`. Modo automático (`autoUpdate` e `checkUpdates` ligados, release com `sha256`): sem janela alguma, baixa, confere, instala, registra cada passo em `app.log` (`crate::log::log(&home, …)`). Caso contrário `popup::offer`. Em `debug_assertions`, `ARGB_STATUS_UPDATE_CURRENT` (ex.: `0.0.1`) força a versão atual, ignora a agenda e não grava estado.
- [ ] **Passo 3: `popup.rs`** com `MessageBoxW` (`MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST`; sem `digest`: pergunta se abre a página e usa `shell::open`). `i18n.rs`: `update_available(new,current)`, `update_up_to_date(v)`, `update_check_failed`, `update_in_progress`, `update_no_checksum`, `update_title`, mais as linhas de log que forem necessárias.
- [ ] **Passo 4: `main.rs`**: `Some("--update")` → `std::process::exit(update::run()/run_now() se houver "--now")`, com erro registrado e código 1. `cargo test --locked`, clippy limpos. Commit `feat(update): processo --update com consulta, conferencia e instalacao`.

### Tarefa 5: bandeja, serviço e página de configuração

**Arquivos:**
- Criar: `src/update/launcher.rs`
- Modificar: `src/win/tray.rs`, `src/app.rs`, `src/server.rs` (rotas), `web/index.html` (aba Ajustes), `tests/server.rs`, `src/update/mod.rs` (apenas `#[cfg(windows)] pub mod launcher;`)

**Interfaces — consome:** `update::options::{load_options, save_options}`, `update::schedule`, `update::EXIT_RETRY` (Tarefa 1), `win::timer::WaitableTimer` e `win::instance::Event` (Tarefa 2 e existente), `update::can_check()` (Tarefa 4; enquanto não existir, `update::release::current().is_some()`).
**Produz:** `Launcher { new() -> Result<Self>, set_enabled(bool), handles() -> Vec<HANDLE>, on_wake(HANDLE), forget_child() -> bool }` (porte de `launcher.rs` do mchose); rotas `GET /update` → `{"version","canCheck","checkUpdates","autoUpdate"}`, `PUT /update` (corpo `{"checkUpdates":bool,"autoUpdate":bool}`; objeto inválido ou campo não booleano → 400 e nada gravado; grava e aciona o `Event`), `POST /update/check` (409 se `!canCheck`; senão inicia `current_exe --update --now` sem esperar, 204).

- [ ] **Passo 1: testes primeiro** — porte os de `launcher.rs` (código de saída 2 rearma em 1 h; `FIRST_DELAY` 300 s; `PERIOD` entre `DAY+5min` e `DAY+60min`; sem filho só o timer é esperado; desligar cancela o timer) e em `tests/server.rs`: `GET /update` com padrões; `PUT` válido e depois `GET`; `PUT` com `{"checkUpdates":"sim"}` e com `[]` → 400 e arquivo intacto; `POST /update/check` num build de teste (sem `APP_VERSION`) → 409.
- [ ] **Passo 2: `launcher.rs` e `tray.rs`** — leia `C:\Users\Medeiroz\code-win\mchose-v9-pro-audio-switcher\src\tray.rs` e porte o laço de espera: índice 0 = `quit`, 1 = `changed`, depois `launcher.handles()`; `WAIT_OBJECT_0 + n` para a mensagem; `WAIT_FAILED` chama `forget_child()`. A bandeja cria o `Launcher`, lê `load_options` ao abrir (`set_enabled(checkUpdates)`), e a espera passa a ser `[quit, changed] + launcher.handles()` (recalculado a cada volta); `changed` dispara releitura das opções. Nada de thread nova. `app.rs` cria o `Event` e o dá ao `Options` do serviço (`on_update_changed: Option<Box<dyn Fn() + Send + Sync>>`) e à bandeja. Acrescentar o campo quebra todo literal `Options {`: `grep -rn "Options {" src tests` e ajuste todos.
- [ ] **Passo 3: `server.rs`** — as três rotas acima, depois das verificações de Host/Origin/Content-Type que já existem. `GET /health` ganha `canUpdate`.
- [ ] **Passo 4: `web/index.html`** — na aba **Ajustes**, bloco "Atualizações": caixa "Verificar atualizações", caixa "Atualizar automaticamente" (desabilitada com a primeira desligada), botão "Verificar agora" (desabilitado e com dica se `!canCheck`, "versão de desenvolvimento"), versão atual. Salva ao marcar (`PUT /update`, com `Content-Type: application/json`, senão o servidor devolve 415), independente do botão Salvar das cores. Texto em português, como o resto da página.
- [ ] **Passo 5:** `cargo test --locked` e clippy limpos; medir a memória da bandeja (Working Set privado) antes e depois e anotar no commit se passar de 1 MB de diferença. Commit `feat(update): temporizador na bandeja, rotas e opcoes na pagina`.

---

## Onda 3 (coordenador)

- [ ] Integrar os branches, resolver `update/mod.rs` e `i18n.rs`, `cargo test --locked`, clippy, `node --test test/plugin-signalrgb.test.mjs`.
- [ ] Revisar o diff inteiro contra este plano e o código do mchose (revisor independente).
- [ ] **E2E grátis antes de publicar:** build local de release com `$env:APP_VERSION='0.4.1'` (GNU), rodar `argb-status.exe --update` com `ARGB_STATUS_HOME` temporário e ver nos logs: acha a v0.4.4, baixa pelo redirecionamento, confere o digest e roda o instalador (que fecha o processo). A v0.4.4 não tem `/RELAUNCH`, então não reabre: isso é coberto pelo `test.ps1` no CI.
- [ ] Subir para `main` (dispara o workflow de release → `v0.4.N` com o atualizador), conferir CI verde, o asset e o `digest` na release.
- [ ] Esperar o workflow da N terminar por inteiro antes de empurrar a N+1 (`cancel-in-progress` cancela o push anterior em `main`). Quem está na 0.4.4 ou antes precisa de uma instalação manual da N; dizer isso no corpo da release e no relatório.
- [ ] Teste de ponta a ponta: instalar a release N, publicar a N+1 (mudança mínima fora de `docs/` e `*.md`), rodar `argb-status --update` e ver `GET /health` passar a `version` N+1 com a bandeja reaberta; ler `app.log`.
