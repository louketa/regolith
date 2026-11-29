-- Logo LUQUETA do dashboard com "shader" de cores (o mesmo do crater): faixas diagonais que deslizam entre as duas
-- cores de destaque do tema. Nada de hex fixo: as cores saem dos grupos Statement (accent1) e Function (accent2),
-- relidos a cada frame, então a troca de tema (`theme set`, WezTerm, tmux) vale na hora.
--
-- Truque de custo: cada pixel da letra pertence a uma de BANDS faixas fixas (pela posição); a animação é só redefinir
-- a cor dessas BANDS faixas com nvim_set_hl a cada frame. O nvim aplica sem redesenhar o dashboard.
local M = {}

local WORD = "LUQUETA"
local BANDS = 16
local PERIOD = 5.0 -- segundos para um ciclo accent1 -> accent2 -> accent1
local FRAME_MS = 90
local TAU = math.pi * 2
local WIDE = 100 -- com menos colunas que isso cada pixel vira 1 coluna em vez de 2

-- 5x7, "#" = pixel aceso
local FONT = {
  L = { "#    ", "#    ", "#    ", "#    ", "#    ", "#    ", "#####" },
  U = { "#   #", "#   #", "#   #", "#   #", "#   #", "#   #", " ### " },
  Q = { " ### ", "#   #", "#   #", "#   #", "# # #", "#  ##", " ####" },
  E = { "#####", "#    ", "#    ", "#### ", "#    ", "#    ", "#####" },
  T = { "#####", "  #  ", "  #  ", "  #  ", "  #  ", "  #  ", "  #  " },
  A = { " ### ", "#   #", "#   #", "#####", "#   #", "#   #", "#   #" },
}

-- gatinho que já estava no dashboard, igual ao que era (com as aspas do original)
local CAT = table.concat({
  '  " |\\\\__/,|   (`\\\\ ",',
  '\t" |_ _  |.--.) )",',
  '\t" ( T   )     / ",',
  '\t"(((^_(((/(((_/ ",',
}, "\n")

local function group(k) return "LuquetaShade" .. k end
local function shadow_group(k) return "LuquetaShadow" .. k end

local function fg_of(name)
  local ok, hl = pcall(vim.api.nvim_get_hl, 0, { name = name, link = false })
  return ok and hl.fg or nil
end

local function mix(a, b, t)
  local function ch(c, div) return math.floor(c / div) % 256 end
  local function lerp(div) return math.floor(ch(a, div) + (ch(b, div) - ch(a, div)) * t + 0.5) end
  return lerp(65536) * 65536 + lerp(256) * 256 + lerp(1)
end

local function now() return (vim.uv.hrtime() / 1e9) % PERIOD end

local function paint(t)
  local normal = fg_of("Normal") or 0xffffff
  local a, b = fg_of("Statement") or normal, fg_of("Function") or normal
  local muted = fg_of("Comment") or normal
  for k = 1, BANDS do
    local wave = 0.5 + 0.5 * math.sin(((k - 1) / BANDS - t / PERIOD) * TAU)
    local color = mix(a, b, wave)
    vim.api.nvim_set_hl(0, group(k), { fg = color })
    vim.api.nvim_set_hl(0, shadow_group(k), { fg = mix(color, muted, 0.5) }) -- contorno: cor da faixa apagada
  end
end

--- Linhas do dashboard, montadas como no crater: grade de células (letras separadas por 1 coluna, cada pixel com
--- `px` colunas) e, por cima, um contorno fino da mesma forma deslocado 1 célula para baixo e para a direita.
function M.items()
  local px = vim.o.columns >= WIDE and 2 or 1
  local grid = {}
  for y = 1, 7 do
    local row = {}
    for i = 1, #WORD do
      if i > 1 then row[#row + 1] = false end
      for x = 1, 5 do
        local on = FONT[WORD:sub(i, i)][y]:sub(x, x) == "#"
        for _ = 1, px do
          row[#row + 1] = on
        end
      end
    end
    grid[y] = row
  end
  local width = #grid[1]
  local function at(y, x) return grid[y] ~= nil and grid[y][x] == true end
  local function shifted(y, x) return y > 1 and x > 1 and at(y - 1, x - 1) end
  -- faixa da célula: x em colunas, linhas agrupadas de 2 em 2 (igual ao hub)
  local function band(y, x)
    local phase = (x - 1) * 0.045 + math.floor((y - 1) / 2) * 0.13
    return math.floor((phase - math.floor(phase)) * BANDS) + 1
  end

  local items = {}
  for y = 1, 8 do
    local segs = {}
    local function push(text, hl)
      local last = segs[#segs]
      if last and last.hl == hl then
        last[1] = last[1] .. text
      else
        segs[#segs + 1] = { text, hl = hl }
      end
    end
    for x = 1, width + 1 do
      if at(y, x) then
        push("█", group(band(y, x)))
      elseif shifted(y, x) then
        local down, right = shifted(y + 1, x), shifted(y, x + 1)
        if down and right then
          push(" ", nil)
        else
          local symbol = (not down and not right) and "┘" or (right and "─" or "│")
          push(symbol, shadow_group(band(y, x)))
        end
      else
        push(" ", nil)
      end
    end
    items[#items + 1] = { text = segs, align = "center", padding = y == 8 and 1 or 0 }
  end
  items[#items + 1] = { text = { { CAT, hl = "SnacksDashboardHeader" } }, align = "center" }
  return items
end

local timer

local function dashboard_visible()
  for _, win in ipairs(vim.api.nvim_list_wins()) do
    if vim.bo[vim.api.nvim_win_get_buf(win)].filetype == "snacks_dashboard" then return true end
  end
  return false
end

local function stop()
  if not timer then return end
  timer:stop()
  timer:close()
  timer = nil
end

--- Liga a animação (ao abrir o dashboard); ela se desliga sozinha quando o dashboard some.
function M.start()
  paint(now())
  if timer then return end
  timer = vim.uv.new_timer()
  timer:start(
    FRAME_MS,
    FRAME_MS,
    vim.schedule_wrap(function()
      if not dashboard_visible() then return stop() end
      paint(now())
    end)
  )
end

function M.setup()
  local au = vim.api.nvim_create_augroup("luqueta_logo", { clear = true })
  vim.api.nvim_create_autocmd("User", { group = au, pattern = "SnacksDashboardOpened", callback = M.start })
  -- `hi clear` do colorscheme apaga as faixas: repinta na hora em vez de esperar o próximo frame
  vim.api.nvim_create_autocmd("ColorScheme", {
    group = au,
    callback = function()
      if timer then paint(now()) end
    end,
  })
end

return M
