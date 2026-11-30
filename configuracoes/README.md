# configuracoes

O regolith lê daqui o que é seu. Esta pasta é ignorada pelo git (menos este arquivo e `exemplos/`).
Não precisa editar à mão: a aba **Criar** (TUI e GUI) cria e altera grupos, sistemas, abas e conexões SSH.

| Arquivo | O que define |
|---|---|
| `grupos.toml` | grupos (produtos ou clientes) e a ordem deles |
| `modos.toml` | modos (Local, Produção...): as sub-abas de Sistemas |
| `projects/<nome>/services.toml` | sistemas que dá para iniciar, parar e observar |
| `tabs/*.toml` | abas novas: um comando vira lista, tabela ou texto |
| `qa.conf` | checagens da aba QA (`exemplos/qa.conf` e `exemplos/tabs/qa.toml`) |
| `ssh.toml` | conexões da aba SSH |
| `prospeccao.toml` | estado e cidade que vêm escolhidos na Prospecção |
| `wtf.toml`, `smith.toml`, `daily.toml`, `settings.toml` | painéis e preferências |

`bots*.toml` e arquivos `*.token` têm senha e continuam em `~/.config/regolith`.

A ligação com `~/.config/regolith/configuracoes` é feita por `scripts/configuracoes.sh` (o `install.sh` já roda).
Arquivos que você já tinha em `~/.config/regolith` aparecem aqui como links.
Cada gravação pela aba Criar guarda a versão anterior em `.bak`.
