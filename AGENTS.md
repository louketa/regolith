# Regolith: instruções compartilhadas

Antes de agir, leia este arquivo e o `README.pt-BR.md`. Este é um monorepo pessoal com três áreas: `crater/` contém o hub e o motor de temas, `orbit/` contém os dotfiles e `configuracoes/` contém exemplos de configuração.

Se `CLAUDE.md` estiver disponível na raiz, leia-o também: ele contém contexto local adicional e regras pessoais que não são versionados neste repositório público. Nunca copie para arquivos públicos dados pessoais, nomes de clientes, caminhos locais, credenciais ou instruções do diretório privado.

Mantenha alterações do motor Rust em `crater/`, configurações de ambiente em `orbit/` e scripts que coordenam as duas áreas em `scripts/`. O terminal e a janela compartilham o backend; mudanças de comportamento de produto devem considerar ambos.

O motor `theme` aplica paletas ao terminal e aos aplicativos que têm integração própria. Agentes sem suporte a tema personalizado usam as cores ANSI do terminal. Preserve alterações locais e não faça commit sem pedido explícito.
