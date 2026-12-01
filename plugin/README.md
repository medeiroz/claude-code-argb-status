# argb-status

Mostra nas luzes do gabinete o que as sessões do Claude Code estão fazendo: por padrão, pulsos laranja quando precisa
de você, verdes quando termina e azuis em etapas e subagentes. Efeitos e regras são seus para mudar. O efeito escolhido
no SignalRGB volta sozinho.

Este plugin é instalado pelo programa `argb-status.exe` (comando `setup`), que escreve o `hooks.json` com o caminho
do próprio `.exe`. Precisa do SignalRGB aberto com o plugin `ARGB_Status_Colorful.js`. Os hooks apenas observam:
nunca aprovam nem negam nada. O programa escuta somente em 127.0.0.1; ele recebe os eventos do Claude Code (com
mensagens e comandos), aproveita apenas o necessário para as luzes e descarta o resto sem gravar.

Configuração: http://127.0.0.1:17918/ ou o comando `/argb-status:config`.
