# configuracoes

O regolith lê daqui o que é seu. Esta pasta é ignorada pelo git (menos este arquivo e `exemplos/`).
Não precisa editar à mão: a aba **Criar** (TUI e GUI) cria e altera grupos, sistemas, abas e conexões SSH.

| Arquivo | O que define |
|---|---|
| `grupos.toml` | sub-abas de Sistemas e quem entra em cada uma |
| `projects/<nome>/services.toml` | sistemas que dá para iniciar, parar e observar |
| `tabs/*.toml` | abas novas: um comando vira lista, tabela ou texto |
| `ssh.toml` | conexões da aba SSH |
| `wtf.toml`, `smith.toml`, `daily.toml`, `settings.toml` | painéis e preferências |

`bots*.toml` e arquivos `*.token` têm senha e continuam em `~/.config/regolith`.

A ligação com `~/.config/regolith/configuracoes` é feita por `scripts/configuracoes.sh` (o `install.sh` já roda).
Arquivos que você já tinha em `~/.config/regolith` aparecem aqui como links.
Cada gravação pela aba Criar guarda a versão anterior em `.bak`.
