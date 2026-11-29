-- SASS (indented) / SCSS support: treesitter parsers + somesass language server.
return {
  {
    "nvim-treesitter/nvim-treesitter",
    opts = function(_, opts)
      opts.ensure_installed = opts.ensure_installed or {}
      vim.list_extend(opts.ensure_installed, { "css", "scss" })
    end,
  },
  {
    "neovim/nvim-lspconfig",
    opts = {
      servers = {
        somesass_ls = {
          filetypes = { "sass", "scss" },
        },
      },
    },
  },
  {
    "mason-org/mason.nvim",
    opts = function(_, opts)
      opts.ensure_installed = opts.ensure_installed or {}
      vim.list_extend(opts.ensure_installed, { "some-sass-language-server" })
    end,
  },
}
