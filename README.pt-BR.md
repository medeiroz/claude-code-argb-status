# Claude Code ARGB Status

[English](README.md) · **Português**

Um app de bandeja do Windows que mostra o que as sessões do [Claude Code](https://code.claude.com/docs) estão
fazendo nas luzes ARGB do gabinete, pelo [SignalRGB](https://signalrgb.com/). Pulsa em laranja quando o Claude
precisa de você, em verde quando termina, em azul quando uma etapa ou um subagente acaba, e devolve as luzes ao
efeito que você escolheu no SignalRGB.

> Projeto independente, sem vínculo com a Anthropic, o SignalRGB ou a COLORFUL. Feito para **uma montagem**: a
> placa-mãe COLORFUL CVN B850M GAMING FROZEN V14A (USB `2F4C:1013`) com todas as luzes nas posições 120 a 139 da
> controladora. Para outro hardware, adapte `signalrgb/ARGB_Status_Colorful.js` e as zonas em `src/config.rs`.

## Instalar

1. Baixe `ClaudeCodeArgbStatus-Setup-<versão>.exe` na
   [última release](https://github.com/medeiroz/claude-code-argb-status/releases/latest).
2. Execute. Ele não pede direitos de administrador.

O instalador não é assinado: se o Windows mostrar o aviso do SmartScreen, clique em "Mais informações" e depois
em "Executar assim mesmo".

Ele copia o programa, faz o programa iniciar com o Windows, instala o plugin do SignalRGB (reiniciando o SignalRGB
se o plugin mudou) e registra o plugin do Claude Code com o comando `claude`. Se o `claude` não for encontrado, os
arquivos do plugin são escritos assim mesmo e o comando para rodar à mão está em
`%USERPROFILE%\.argb-status\app.log`.

Para atualizar à mão, instale a nova versão por cima (o app também sabe fazer isso, veja
[Atualizações](#atualizações)). Para remover, use "Aplicativos instalados" do Windows; suas configurações ficam em
`%USERPROFILE%\.argb-status`.

## Uso

| Quando | Luz | Dura |
|---|---|---|
| Pergunta, plano para aprovar, pedido de permissão ou formulário | laranja pulsando | 8 pulsos (12 s); termina antes se você responder |
| O Claude terminou | verde pulsando | 3 pulsos (2,1 s) |
| Terminou com tarefa em segundo plano | verde e azul pulsando | 4 pulsos (2,8 s) |
| Subagente, tarefa ou etapa da lista concluída | azul pulsando | 3 pulsos (2,1 s) |
| Erro da API | vermelho pulsando | 5 pulsos (3,5 s) |
| Limite de uso | roxo pulsando | 5 pulsos (7,5 s) |
| Resumindo a conversa (`/compact`) | roxo escuro pulsando | enquanto durar, no máximo 3 min |
| O Claude está trabalhando (da sua mensagem até ele parar) | o gabinete apaga e uma luz ciano corre pelas fans | enquanto trabalha, no máximo 1 h |

Os avisos pulsam e devolvem as luzes. A luz que corre é a que fica: só enquanto o Claude trabalha, e todos os
outros efeitos aparecem por cima dela. Para ficar sem ela, apague a regra na página de configuração.

O ícone da bandeja: clique nele para abrir a página de configuração (`http://127.0.0.1:17918/`); com o botão
direito há **Abrir configuração**, **Iniciar com o Windows**, a versão em uso e **Sair**. A versão também aparece na
dica do ícone e ao lado do título da página de configuração. Sair encerra o app; ele volta na próxima
sessão ou mensagem do Claude Code. Para silenciar as luzes de vez, desligue "Avisos ligados" na página.

No Claude Code, `/argb-status:config` ajuda a mudar as configurações por conversa.

### Efeitos e regras

Você cria **efeitos** (uma ou duas cores; pulsar ou piscar; velocidade; quantas vezes; onde) e **regras** que dizem
qual efeito cada momento acende: escolha o hook, as ferramentas (`mcp__servidor__*` vale para um conector inteiro)
ou o tipo, e se o efeito repete enquanto a situação durar. Além de pulsar e piscar, um efeito pode **correr**: o
gabinete assume a cor de fundo que você escolher ("apagado" esconde o seu efeito) e uma luz da cor escolhida corre
pelas fans, com a velocidade da volta, o tamanho do rastro e o sentido a seu critério. A ordem dos efeitos é a
prioridade. As configurações
ficam em `%USERPROFILE%\.argb-status\config.json`, que só guarda o que difere do padrão.

## Atualizações

Duas caixas na aba **Ajustes** da página de configuração:

- **Verificar atualizações** (ligada por padrão): cerca de 5 minutos depois de o programa abrir, e depois uma
  vez por dia, ele consulta no GitHub a versão mais recente. Se houver versão nova e a segunda caixa estiver
  desmarcada, uma janela oferece instalá-la; "Não" pergunta de novo no dia seguinte.
- **Atualizar automaticamente** (ligada por padrão, e só disponível com a primeira marcada): sem janela. O
  programa baixa o instalador, instala em segundo plano e se abre de novo; o ícone da bandeja some por alguns
  segundos.

A aba também mostra a versão instalada, com um botão **Verificar agora** que consulta o GitHub na hora,
independentemente das duas caixas. Ele sempre responde numa janela e nunca instala sem perguntar. Um build feito
localmente não tem número de versão para comparar, então não verifica nada.

O instalador só roda depois que o tamanho e o SHA-256 conferem com o que o GitHub publica para a release, e só se
vier das releases deste repositório. O instalador não é assinado (veja acima). Uma consulta que falha é repetida
uma hora depois, até 3 vezes por dia.

Suas escolhas ficam em `%USERPROFILE%\.argb-status\update-options.json` e o momento da última consulta em
`update-state.json`; cada passo é registrado no `app.log` da mesma pasta.

Quem está na 0.4.4 ou antes precisa instalar a próxima release à mão uma vez; dali em diante o app se atualiza
sozinho.

## Consumo

Medido no build de release com o ícone da bandeja: cerca de **2 MB de memória** (1,8 MB na coluna Memória do
Gerenciador de Tarefas; 11 MB contando as páginas compartilhadas com o Windows), nenhum processador parado, 0,16 ms de processador por evento, e o resultado de uma ferramenta de
60 MB é lido em fluxo sem crescer. O Claude Code entrega os eventos direto ao programa por HTTP; só a abertura da
sessão e cada mensagem sua rodam o `.exe` uma vez, para iniciar o app se ele não estiver rodando. O relógio de
40 ms das luzes só existe enquanto um efeito toca.

## Privacidade

O Claude Code entrega cada evento inteiro, com o conteúdo da conversa, ao programa em `127.0.0.1`. O programa usa o
nome do evento, a sessão, a pasta, o nome da ferramenta e uma impressão digital da chamada, e descarta o resto sem
gravar. O `seen.json` guarda só os nomes de ferramentas e pastas vistos, para oferecer como opção. Se outro programa
ocupar a porta 17918 enquanto este não estiver rodando, ele receberia os eventos.

## Como funciona

```
Claude Code ── hooks ──► argb-status.exe (127.0.0.1:17918) ── UDP 17917 ──► plugin do SignalRGB ──► LEDs
```

- `src/`: o programa. `config`, `rules`, `engine` e `frame` são lógica pura; `server` é o serviço local; `hookcmd`
  é o hook de comando; `setup` registra os plugins; `win/` é a bandeja, o início com o Windows e a instância única.
- `plugin/`: o plugin do Claude Code (hooks, comando de configuração). O `setup` o escreve com o caminho do `.exe`.
- `signalrgb/`: o plugin que pinta a camada por cima do efeito; sem mensagens por meio segundo, o efeito volta
  sozinho. Só precisa do SignalRGB aberto.
- `web/index.html`: a página de configuração, embutida no `.exe`.

Os hooks apenas observam: nunca aprovam nem negam nada.

## Compilar

Precisa de Rust no Windows.

```powershell
cargo test
cargo build --release
./installer/build.ps1            # instalador; precisa do PowerShell 7 e do Inno Setup 6
```

O teste do plugin do SignalRGB roda no Node: `node --test test/plugin-signalrgb.test.mjs`.

Com a toolchain GNU (`x86_64-pc-windows-gnu`), se o Rust não achar as ferramentas do MinGW, aponte para elas em
`.cargo/config.toml` (arquivo local, fora do Git):

```toml
[target.x86_64-pc-windows-gnu]
rustflags = ["-Cdlltool=C:/caminho/mingw64/bin/dlltool.exe"]

[env]
WINDRES = "C:/caminho/mingw64/bin/windres.exe"
AR = "C:/caminho/mingw64/bin/ar.exe"
```

Sem o `windres`, o `.exe` compilado localmente fica sem ícone e sem informações de versão.

O ícone é desenhado em `src/icon.rs`; depois de mudá-lo, rode `cargo test write_app_icon -- --ignored` para
atualizar `assets/app.ico`.

## Releases

Cada push na `main` que muda mais do que documentação publica a release `v<major.minor>.<número>`, com
`major.minor` vindo do `Cargo.toml` e o número crescendo sozinho. Para ir de 0.4 a 0.5, mude a versão no
`Cargo.toml`. Não é preciso criar tags à mão.

## Licença

[MIT](LICENSE). O protocolo da controladora foi aprendido com o plugin da comunidade do SignalRGB para
placas-mãe chinesas (nollie/chinese-motherboard); o plugin deste repositório foi escrito do zero.
