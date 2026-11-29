-- light-catppuccin-latte: colorscheme exportado do sistema `theme` (autocontido). Base wildcharm + fundo transparente.
vim.cmd("hi clear")
if vim.fn.exists("syntax_on") == 1 then vim.cmd("syntax reset") end
vim.o.termguicolors = true
vim.o.background = "dark"
pcall(vim.cmd.colorscheme, "wildcharm")
vim.g.colors_name = "light-catppuccin-latte"

local P = (function()
return {
  name = 'light-catppuccin-latte',
  colorscheme = 'generated',
  colors = {
    bg = '#eff1f5',
    bg_alt = '#e6e9ef',
    bg_deep = '#dce0e8',
    fg = '#4c4f69',
    dim = '#6a6d81',
    subtle = '#64677a',
    delim = '#5f6275',
    line = '#ccd0da',
    sel = '#c9cfe0',
    sel_fg = '#4c4f69',
    accent1 = '#8839ef',
    accent2 = '#13777d',
    red = '#d20f39',
    green = '#317b21',
    yellow = '#9f6515',
    blue = '#1560f5',
    magenta = '#c41e98',
    cyan = '#13777d',
    white = '#232634',
  },
  diff = {
    add = '#d6efd0',
    change = '#d3def9',
    delete = '#f7d3da',
    text = '#c5d1f2',
  },
}
end)()
local k = P.colors
local c = {
  fg = k.fg, dim = k.dim, panel = k.bg_alt, deep = k.bg_deep, line = k.line,
  cyan = k.accent2, pink = k.accent1, blue = k.blue, violet = k.magenta,
  mint = k.green, yellow = k.yellow, sel = k.sel, bg = k.bg,
  subtle = k.subtle, delim = k.delim,
}
local D = P.diff

local function hl(group, opts) vim.api.nvim_set_hl(0, group, opts) end

-- fundo transparente
for _, g in ipairs({ "Normal", "NormalNC", "NormalFloat", "SignColumn", "EndOfBuffer", "FoldColumn",
  "MsgArea", "NeoTreeNormal", "NeoTreeNormalNC", "NeoTreeEndOfBuffer", "WhichKeyNormal",
  "SnacksNormal", "SnacksPicterNormal" }) do
  hl(g, { fg = c.fg, bg = "NONE" })
end
hl("EndOfBuffer", { fg = c.bg, bg = "NONE" })

-- sintaxe
hl("Comment", { fg = c.dim, italic = true })
hl("Constant", { fg = c.yellow })
hl("String", { fg = c.mint })
hl("Character", { fg = c.mint })
hl("Number", { fg = c.yellow })
hl("Boolean", { fg = c.yellow, bold = true })
hl("Identifier", { fg = c.fg })
hl("Function", { fg = c.cyan })
hl("Statement", { fg = c.pink })
hl("Conditional", { fg = c.pink })
hl("Repeat", { fg = c.pink })
hl("Keyword", { fg = c.pink, italic = true })
hl("Operator", { fg = c.violet })
hl("Exception", { fg = c.pink })
hl("PreProc", { fg = c.violet })
hl("Include", { fg = c.violet })
hl("Type", { fg = c.blue })
hl("Structure", { fg = c.blue })
hl("Special", { fg = c.cyan })
hl("Delimiter", { fg = c.delim })
hl("Title", { fg = c.pink, bold = true })
hl("Directory", { fg = c.cyan })
hl("Todo", { fg = c.bg, bg = c.yellow, bold = true })

-- interface
hl("Cursor", { fg = c.bg, bg = c.pink })
hl("CursorLine", { bg = c.panel })
hl("CursorLineNr", { fg = c.pink, bold = true })
hl("LineNr", { fg = c.dim })
hl("Visual", { bg = c.sel })
hl("Search", { fg = c.bg, bg = c.pink })
hl("IncSearch", { fg = c.bg, bg = c.cyan, bold = true })
hl("CurSearch", { fg = c.bg, bg = c.cyan, bold = true })
hl("MatchParen", { fg = c.cyan, bold = true, underline = true })
hl("NonText", { fg = c.subtle })
hl("Whitespace", { fg = c.line })
hl("ColorColumn", { bg = c.panel })
hl("Folded", { fg = c.dim, bg = c.panel })
hl("WinSeparator", { fg = c.line, bg = "NONE" })
hl("VertSplit", { fg = c.line, bg = "NONE" })
hl("FloatBorder", { fg = c.pink, bg = "NONE" })
hl("FloatTitle", { fg = c.cyan, bg = "NONE", bold = true })
hl("Pmenu", { fg = c.fg, bg = c.panel })
hl("PmenuSel", { fg = c.cyan, bg = c.sel, bold = true })
hl("PmenuSbar", { bg = c.panel })
hl("PmenuThumb", { bg = c.pink })
hl("StatusLine", { fg = c.fg, bg = c.deep })
hl("StatusLineNC", { fg = c.dim, bg = c.deep })
hl("TabLine", { fg = c.dim, bg = c.deep })
hl("TabLineFill", { bg = c.deep })
hl("TabLineSel", { fg = c.cyan, bg = c.bg, bold = true })

-- diagnósticos e diff
hl("DiagnosticError", { fg = c.pink })
hl("DiagnosticWarn", { fg = c.yellow })
hl("DiagnosticInfo", { fg = c.cyan })
hl("DiagnosticHint", { fg = c.blue })
hl("DiagnosticUnderlineError", { undercurl = true, sp = c.pink })
hl("DiagnosticUnderlineWarn", { undercurl = true, sp = c.yellow })
hl("DiagnosticUnderlineInfo", { undercurl = true, sp = c.cyan })
hl("DiagnosticUnderlineHint", { undercurl = true, sp = c.blue })
hl("DiffAdd", { bg = D.add })
hl("DiffChange", { bg = D.change })
hl("DiffDelete", { bg = D.delete })
hl("DiffText", { bg = D.text })
hl("Added", { fg = c.mint })
hl("Changed", { fg = c.blue })
hl("Removed", { fg = c.pink })

-- plugins
-- picker (snacks): diretório/caminho legíveis em vez de quase invisíveis
hl("SnacksPickerDir", { fg = c.subtle })
hl("SnacksPickerPathHidden", { fg = c.subtle })
hl("SnacksPickerPathIgnored", { fg = c.dim })
hl("SnacksPickerComment", { fg = c.dim })
hl("SnacksPickerTotals", { fg = c.dim })
hl("SnacksPickerIdx", { fg = c.dim })
hl("SnacksPickerPrompt", { fg = c.pink, bold = true })
hl("SnacksPickerMatch", { fg = c.cyan, bold = true })
hl("SnacksPickerListCursorLine", { bg = c.sel })
hl("SnacksPickerBorder", { fg = c.pink })
hl("SnacksPickerTitle", { fg = c.cyan, bold = true })
hl("SnacksDashboardHeader", { fg = c.pink })
hl("SnacksDashboardKey", { fg = c.cyan, bold = true })
hl("NeoTreeDirectoryName", { fg = c.cyan })
hl("NeoTreeDirectoryIcon", { fg = c.cyan })
hl("NeoTreeRootName", { fg = c.pink, bold = true })
hl("NeoTreeGitModified", { fg = c.blue })
hl("NeoTreeGitAdded", { fg = c.mint })
-- neo-tree: o plugin só define estes grupos como "default" com cinzas fixos (#141414/#777777), então sem isto as abas
-- (Files / Buffers / Git) e vários elementos ficam cinza e não acompanham o tema
hl("NeoTreeTabActive", { fg = c.cyan, bg = c.sel, bold = true })
hl("NeoTreeTabInactive", { fg = c.dim, bg = c.deep })
hl("NeoTreeTabSeparatorActive", { fg = c.pink, bg = c.sel })
hl("NeoTreeTabSeparatorInactive", { fg = c.line, bg = c.deep })
hl("NeoTreeTitleBar", { fg = c.bg, bg = c.pink, bold = true })
hl("NeoTreeFloatTitle", { fg = c.cyan, bold = true })
hl("NeoTreeFloatBorder", { fg = c.pink })
hl("NeoTreeWinSeparator", { fg = c.line, bg = "NONE" })
hl("NeoTreeCursorLine", { bg = c.sel, bold = true })
hl("NeoTreeFileName", { fg = c.fg })
hl("NeoTreeFileNameOpened", { fg = c.cyan, bold = true })
hl("NeoTreeIndentMarker", { fg = c.line })
hl("NeoTreeExpander", { fg = c.dim })
hl("NeoTreeDimText", { fg = c.dim })
hl("NeoTreeDotfile", { fg = c.subtle })
hl("NeoTreeHiddenByName", { fg = c.subtle })
hl("NeoTreeMessage", { fg = c.dim, italic = true })
hl("NeoTreeFilterTerm", { fg = c.cyan, bold = true })
hl("NeoTreeBufferNumber", { fg = c.dim })
hl("NeoTreeModified", { fg = c.yellow })
hl("NeoTreeSymbolicLinkTarget", { fg = c.violet })
hl("NeoTreeGitUntracked", { fg = c.yellow, italic = true })
hl("NeoTreeGitDeleted", { fg = c.pink })
hl("NeoTreeGitConflict", { fg = c.pink, bold = true, italic = true })
hl("NeoTreeGitIgnored", { fg = c.dim })
hl("NeoTreeGitRenamed", { fg = c.violet })
hl("NeoTreeGitStaged", { fg = c.mint })
hl("NeoTreeGitUnstaged", { fg = c.yellow })
hl("BufferLineFill", { bg = "NONE" })
hl("BufferLineBackground", { fg = c.dim, bg = "NONE" })
hl("BufferLineBufferSelected", { fg = c.cyan, bg = "NONE", bold = true })
hl("BufferLineIndicatorSelected", { fg = c.pink, bg = "NONE" })

-- tema claro: o wildcharm (base escura) deixa para trás cores que só funcionam em fundo escuro (texto claro, caixas
-- #303030 no menu de completion). Todo grupo com cor "estrangeira" (fora da paleta) é adaptado: fundo escuro vira o
-- painel e o texto é escurecido, na mesma matiz, até um contraste legível. As cores da própria paleta não são tocadas.
local function num(s) return tonumber(s:sub(2), 16) end
local function lum(n)
  local function f(v) v = v / 255; return v <= 0.03928 and v / 12.92 or ((v + 0.055) / 1.055) ^ 2.4 end
  return 0.2126 * f(math.floor(n / 65536) % 256) + 0.7152 * f(math.floor(n / 256) % 256) + 0.0722 * f(n % 256)
end
local function contrast(a, b)
  local x, y = lum(a), lum(b)
  if x < y then x, y = y, x end
  return (x + 0.05) / (y + 0.05)
end
local function darken(n, bgn, want)
  for f = 1, 0, -0.04 do
    local r, g, b = math.floor(n / 65536) % 256 * f, math.floor(n / 256) % 256 * f, n % 256 * f
    local out = math.floor(r) * 65536 + math.floor(g) * 256 + math.floor(b)
    if contrast(out, bgn) >= want then return out end
  end
  return 0
end

if lum(num(k.bg)) > 0.5 then
  -- o wildcharm define estes grupos com um lilás claro (#e0e2ea) em vez de ligá-los a Identifier: sem isto parâmetros
  -- e variáveis somem no fundo claro
  for _, g in ipairs({ "@variable", "@variable.parameter", "@variable.member" }) do
    hl(g, { link = "Identifier" })
  end
  local own = {}
  for _, v in pairs(k) do
    if type(v) == "string" and v:match("^#%x%x%x%x%x%x$") then own[num(v)] = true end
  end
  local base, panel = num(k.bg), num(k.bg_alt)
  for name, d in pairs(vim.api.nvim_get_hl(0, {})) do
    if not d.link then
      local new = vim.deepcopy(d)
      if d.bg and not own[d.bg] and lum(d.bg) < 0.25 then new.bg = panel end
      local under = new.bg or base
      if d.fg and not own[d.fg] and contrast(d.fg, under) < 3.5 then new.fg = darken(d.fg, under, 4.5) end
      if new.fg ~= d.fg or new.bg ~= d.bg then pcall(vim.api.nvim_set_hl, 0, name, new) end
    end
  end
end
