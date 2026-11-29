-- Colorscheme padrão e logo da home (dashboard do snacks.nvim; o logo animado vive em config/luqueta_logo.lua)
return {
  {
    "LazyVim/LazyVim",
    opts = {
      -- colorscheme vem do sistema de temas global (`theme`); classic = wildcharm de sempre
      colorscheme = function()
        require("config.theme").apply()
      end,
    },
  },

  {
    "folke/snacks.nvim",
    init = function() require("config.luqueta_logo").setup() end,
    opts = {
      dashboard = {
        sections = {
          function() return require("config.luqueta_logo").items() end,
          { section = "keys", gap = 1, padding = 1 },
          { section = "startup" },
        },
      },
    },
  },
}
