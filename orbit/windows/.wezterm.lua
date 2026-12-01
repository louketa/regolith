local wezterm = require 'wezterm'
local config = wezterm.config_builder()

-- Mesmo arquivo no Windows (WezTerm -> WSL) e no Linux nativo (Arch)
local IS_WIN = wezterm.target_triple:find('windows') ~= nil

-- Shell: no Windows abre o WSL (distro padrão) direto no home; no Linux usa o shell de login
if IS_WIN then config.default_prog = { 'wsl.exe', '--cd', '~' } end

-- Comando `theme`: dentro do WSL via wsl.exe (sem caminho fixo de usuário), direto no Linux
local THEME_BIN = IS_WIN
  and { 'wsl.exe', '-e', 'sh', '-c', 'exec "$HOME/.local/bin/theme" "$@"', 'theme' }
  or { wezterm.home_dir .. '/.local/bin/theme' }
local function theme_argv(arg)
  local argv = { table.unpack(THEME_BIN) }
  if arg then table.insert(argv, arg) end
  return argv
end

-- ───── Tema ─────
-- Tudo (cores, vidro, abas, fonte…) vem do sistema de temas global: `theme set <nome>` no WSL
-- gera C:\Users\<user>\.wezterm_theme.lua a partir de ~/.config/theme/palettes/<nome>.toml.
-- Atalhos: Ctrl+Alt+G liga/desliga (cyberpunk ↔ clássico); Ctrl+Alt+T / Ctrl+Alt+Shift+T = seletor Alt+Tab de temas.
local theme_file = wezterm.home_dir .. '/.wezterm_theme.lua'
wezterm.add_to_config_reload_watch_list(theme_file) -- recarrega sozinho quando o tema muda

local ok, T = pcall(dofile, theme_file)
if not ok or type(T) ~= 'table' then
  wezterm.log_error('wezterm: tema indisponível (' .. tostring(T) .. '); usando padrão')
  T = {
    name = 'fallback', scheme = {}, frame = {}, extras = {}, palette_ui = {},
    features = { glass = false, opacity = 1.0, fancy_tabs = false, padding = 8,
                 font_size = 11.0, line_height = 1.0, cursor = 'SteadyBlock' },
  }
end
local F = T.features

-- Confirmação de reload para o motor `theme` (barreira da troca de tema): o motor marca o arquivo do tema com
-- `-- nonce: <n>` e espera este arquivo dizer `<tema> <n>`; ele só existe com um WezTerm que sabe confirmar.
local ack_file = wezterm.home_dir .. '/.theme_ack'
local nonce = ''
do local f = io.open(theme_file, 'r'); if f then nonce = f:read('*a'):match('%-%- nonce: (%x+)') or ''; f:close() end end
local function write_ack() local f = io.open(ack_file, 'w'); if f then f:write(T.name .. ' ' .. nonce .. '\n'); f:close() end end
do local f = io.open(ack_file, 'r'); if f then f:close() else write_ack() end end
wezterm.on('window-config-reloaded', function() write_ack() end)

-- Transparência (só Linux nativo): ~/.local/state/wezterm_glass = 'on'|'off', alternado por `wezterm-glass-toggle`
-- (Super+G no Openbox). Não mexe no tema: só tira/põe a translucidez. No Windows/WSL sempre vale o tema.
local glass_state = wezterm.home_dir .. '/.local/state/wezterm_glass'
local glass_on = true
if not IS_WIN then
  wezterm.add_to_config_reload_watch_list(glass_state)
  local gf = io.open(glass_state, 'r')
  if gf then glass_on = (gf:read('*l') or 'on') ~= 'off'; gf:close() end
end

config.color_schemes = { [T.name] = T.scheme }
if next(T.scheme) ~= nil then config.color_scheme = T.name end

local function theme_cmd(arg)
  return wezterm.action_callback(function(window)
    wezterm.background_child_process(theme_argv(arg))
  end)
end

-- Estilo do fundo (só muda a transparência da janela, sem imagem): 'opaque' (pouca transparência, quase sólido),
-- 'none' (transparente, a opacidade do tema) ou 'clear' (muito transparente). Ctrl+Alt+B percorre opaque -> none -> clear;
-- o estado fica em ~/.local/state/wezterm_bgstyle e a config recarrega sozinha. Valor ausente ou antigo (ascii/art) = 'none'.
local bgstyle_file = wezterm.home_dir .. '/.local/state/wezterm_bgstyle'
wezterm.add_to_config_reload_watch_list(bgstyle_file)
local bg_style = 'none'
do local f = io.open(bgstyle_file, 'r'); if f then local v = f:read('*l'); bg_style = (v == 'opaque' or v == 'clear') and v or 'none'; f:close() end end

-- Ctrl+Shift+T: aba nova com uma sessão tmux vazia (sem passar pelo `workspace` do .zshrc, que só vale na primeira aba/janela)
local TMUX_NEW_ARGS = IS_WIN and { 'wsl.exe', '--cd', '~', '-e', 'tmux', 'new-session' } or { 'tmux', 'new-session' }

-- Botão `+` da barra de abas (clique esquerdo): mesma aba vazia do Ctrl+Shift+T. Clique direito/meio mantêm o menu padrão.
wezterm.on('new-tab-button-click', function(window, pane, button, default_action)
  if button == 'Left' then
    window:perform_action(wezterm.action.SpawnCommandInNewTab { args = TMUX_NEW_ARGS }, pane)
    return false
  end
end)

config.keys = {
  -- Ctrl+Backspace apaga a palavra anterior (manda Ctrl+W; o WezTerm mandaria ^H, igual ao Backspace)
  { key = 'Backspace', mods = 'CTRL', action = wezterm.action.SendKey { key = 'w', mods = 'CTRL' } },
  -- Ctrl+Shift+T: no Windows abre aba nova com tmux; no Arch nativo abre o seletor de temas (fzf com paleta) numa janela
  -- pequena. Aba nova no Arch: botão `+`. No WSL o seletor é prefixo (Ctrl+Space) + - dentro do tmux.
  IS_WIN and { key = 't', mods = 'CTRL|SHIFT', action = wezterm.action.SpawnCommandInNewTab { args = TMUX_NEW_ARGS } }
    or { key = 't', mods = 'CTRL|SHIFT', action = wezterm.action.SpawnCommandInNewWindow {
      args = { wezterm.home_dir .. '/.local/bin/theme-pick' } } },
  -- Ctrl+Alt+D: destaca a aba atual para uma janela nova (o processo, inclusive o cliente tmux, continua vivo)
  { key = 'd', mods = 'CTRL|ALT', action = wezterm.action_callback(function(window, pane)
      pane:move_to_new_window()
    end) },
  -- Ctrl+Alt+R: renomeia a aba atual (Enter vazio volta ao título automático)
  { key = 'r', mods = 'CTRL|ALT', action = wezterm.action.PromptInputLine {
      description = 'Novo nome da aba (vazio = automático):',
      action = wezterm.action_callback(function(window, pane, line)
        if line then window:active_tab():set_title(line) end
      end),
    } },
  { key = 'g', mods = 'CTRL|ALT', action = theme_cmd('toggle') },
  { key = 'b', mods = 'CTRL|ALT', action = wezterm.action_callback(function(window)
      local f = io.open(bgstyle_file, 'w')
      if not f then os.execute('mkdir -p "' .. wezterm.home_dir .. '/.local/state"'); f = io.open(bgstyle_file, 'w') end
      if f then f:write(({ opaque = 'none', none = 'clear', clear = 'opaque' })[bg_style] .. '\n'); f:close() end
    end) },
}

-- Seletor estilo Alt+Tab (Ctrl+Alt+T / Ctrl+Alt+Shift+T): prévia ao vivo, confirma ao soltar Ctrl/Alt.
-- Veja .wezterm_switcher.lua (dados em .wezterm_themes/, gerados por `theme sync`).
local SW = nil            -- instância do seletor (para aba/relógio acompanharem a prévia)
local refresh_status      -- definida mais abaixo (só existe no modo com vidro)
local bg_overrides        -- definida mais abaixo: fundo/opacidade de um tema (usada também na troca instantânea)
local sw_ok, sw = pcall(dofile, wezterm.home_dir .. '/.wezterm_switcher.lua')
if sw_ok and type(sw) == 'table' then
  local setup_ok, err = pcall(function()
    SW = sw.setup(config, wezterm, {
    dir = wezterm.home_dir .. '/.wezterm_themes',
    current = T.name,
    theme_cmd = theme_argv(),
    frame_font = wezterm.font_with_fallback { 'JetBrains Mono', 'Cascadia Code' },
    on_preview = function(window) if refresh_status then refresh_status(window) end end,
    nonce = nonce,
    extra_overrides = function(Tx) if bg_overrides then return (bg_overrides(Tx)) end end,
    })
  end)
  if not setup_ok then wezterm.log_error('switcher: ' .. tostring(err)) end
else
  wezterm.log_error('switcher: módulo indisponível (' .. tostring(sw) .. ')')
end

-- Troca instantânea: o `theme` manda uma variável de usuário (OSC 1337 SetUserVar=theme_switch=<tema>:<nonce>);
-- aplicamos o tema por override na hora, sem esperar o reload do arquivo (~0,5 s). Quando o reload chegar, o override sai.
wezterm.on('user-var-changed', function(window, pane, name, value)
  if name ~= 'theme_switch' or not (SW and SW.apply_theme) then return end
  local tname, tnonce = tostring(value):match('^(.-):(%x*)$')
  SW.apply_theme(window, tname or tostring(value), tnonce or '')
end)

-- Fonte
-- ícones Nerd Font (statusline, prompt) um pouco maiores que o texto
config.font = wezterm.font_with_fallback { 'JetBrains Mono', { family = 'Symbols Nerd Font Mono', scale = 1.2 }, 'Cascadia Code', 'Consolas' }
config.font_size = F.font_size
if F.line_height and F.line_height ~= 1.0 then
  config.line_height = F.line_height
  config.harfbuzz_features = { 'calt=1', 'clig=1', 'liga=1' }
end

-- Janela
config.initial_cols = 130
config.initial_rows = 35
config.scrollback_lines = 10000
config.audible_bell = 'Disabled'
config.window_padding = { left = F.padding, right = F.padding, top = F.padding, bottom = F.padding }
config.default_cursor_style = F.cursor

-- Taxa de quadros: casa com o monitor (165 Hz). Fica antes do `return` do modo sem vidro, senão esse modo roda no padrão (60)
config.animation_fps = 165
config.max_fps = 165

if not F.glass then
  -- ───── Sem vidro (ex.: clássico = visual original) ─────
  config.window_padding = { left = 8, right = 8, top = 6, bottom = 6 }
  if IS_WIN then config.win32_system_backdrop = 'Disable' end
  config.window_background_opacity = 1.0
  config.text_background_opacity = 1.0
  config.use_fancy_tab_bar = false
  config.hide_tab_bar_if_only_one_tab = true
  return config
end

-- ───── Vidro ─────
-- Acrylic = transparência com blur; o padding 0 deixa o tmux encostar nas bordas
if IS_WIN then config.win32_system_backdrop = 'Acrylic' end
-- 'opaque': bem menos transparente (piso de 0.95); 'clear': muito transparente (teto de 0.25), para qualquer tema
local OPAQUE_MIN = 0.95
local CLEAR_MAX = 0.25
config.text_background_opacity = 1.0

-- Opacidade da janela de um tema (`Tx` = dados do tema) conforme o estilo do fundo. Devolve a tabela de overrides;
-- nil se o tema não usa vidro (clássico). Com `config.background` o window_background_opacity NÃO vale para as camadas,
-- então o override leva uma camada única na cor do tema, já com a opacidade (no seletor isto substitui as camadas do
-- tema anterior). Sem vidro no Linux (glass_on = false) a janela fica sólida.
bg_overrides = function(Tx)
  local Fx = Tx.features
  if not Fx.glass then return nil end
  local op = Fx.opacity
  if bg_style == 'opaque' then op = math.max(op, OPAQUE_MIN) elseif bg_style == 'clear' then op = math.min(op, CLEAR_MAX) end
  local win_op = glass_on and op or 1.0
  return {
    window_background_opacity = win_op,
    background = { { source = { Color = Tx.scheme.background }, width = '100%', height = '100%', opacity = win_op } },
  }
end
config.window_background_opacity = bg_overrides(T).window_background_opacity

config.use_resize_increments = true -- redimensiona em múltiplos exatos de célula (sem sobra embaixo)
-- niri: quem define o tamanho da janela é o compositor; o zoom (Ctrl +/-) só muda a fonte, sem tentar redimensionar a janela
if not IS_WIN and os.getenv('NIRI_SOCKET') then config.adjust_window_size_when_changing_font_size = false end
config.inactive_pane_hsb = { saturation = 0.9, brightness = 0.65 }

if F.cursor:find('^Blinking') then
  config.cursor_blink_rate = 700
  config.cursor_blink_ease_in = 'EaseOut'
  config.cursor_blink_ease_out = 'EaseOut'
else
  config.cursor_blink_rate = 0
end
if F.fancy_tabs then
  -- Barra de abas integrada à janela (com botão X em cada aba e botões da janela)
  -- niri (Wayland): o wezterm desenha uma barra CSD cinza extra por cima do INTEGRATED_BUTTONS; só NONE evita a barra dupla (o niri já desenha a borda)
  config.window_decorations = (not IS_WIN and os.getenv('NIRI_SOCKET')) and 'NONE' or 'INTEGRATED_BUTTONS|RESIZE'
  config.integrated_title_button_style = IS_WIN and 'Windows' or 'Gnome'
  config.integrated_title_button_alignment = 'Right'
  config.integrated_title_button_color = 'Auto'
  config.use_fancy_tab_bar = true
  config.hide_tab_bar_if_only_one_tab = false
  config.tab_bar_at_bottom = false
  config.tab_max_width = 64
  config.show_new_tab_button_in_tab_bar = true

  local frame = {
    font = wezterm.font_with_fallback { 'JetBrains Mono', 'Cascadia Code' },
    font_size = 10.5,
  }
  for k, v in pairs(T.frame) do frame[k] = v end
  config.window_frame = frame
end

local icons = {
  zsh = '', bash = '', fish = '', nvim = '', vim = '', node = '',
  python = '', python3 = '', ssh = '󰣀', docker = '', git = '', lazygit = '',
  tmux = '', htop = '', btop = '', php = '', ruby = '', go = '', cargo = '',
  wsl = '', ['wsl.exe'] = '',
}

local TAB_MIN = 26 -- largura mínima (em caracteres) do título de cada aba

wezterm.on('format-tab-title', function(tab, tabs, panes, cfg, hover, max_width)
  local pane = tab.active_pane
  local proc = (pane.foreground_process_name or ''):match('([^/\\]+)$') or ''
  proc = proc:gsub('%.exe$', '')
  local icon = icons[proc] or ''
  local cwd = pane.current_working_dir
  local dir = cwd and cwd.file_path and cwd.file_path:match('([^/]+)/?$') or nil
  local title = tab.tab_title
  if not title or #title == 0 then title = dir or pane.title end
  title = wezterm.truncate_right(title, math.max(TAB_MIN, max_width - 10))
  title = wezterm.pad_right(title, TAB_MIN)
  local idx = tab.tab_index + 1
  local PT = SW and SW.preview_data and SW.preview_data() or nil   -- tema em prévia (seletor), se houver
  local a1, a2 = (PT and PT.accent1) or T.accent1, (PT and PT.accent2) or T.accent2
  if tab.is_active then
    return {
      { Foreground = { Color = a1 } },
      { Text = ' ▍' },
      { Foreground = { Color = a2 } },
      { Attribute = { Intensity = 'Bold' } },
      { Text = icon .. ' ' .. idx .. ' ' .. title .. ' ' },
    }
  end
  return ' ' .. icon .. ' ' .. idx .. ' ' .. title .. ' '
end)

-- Detalhes extras (busca, modo cópia, paleta de comandos) com as cores do tema
config.visual_bell = { fade_in_duration_ms = 60, fade_out_duration_ms = 140, target = 'CursorColor' }
config.bold_brightens_ansi_colors = 'BrightAndBold'
config.colors = T.extras
-- config.colors substitui o esquema inteiro: sem isto a aba ativa da barra integrada fica preta nos temas claros
if T.scheme.tab_bar then config.colors.tab_bar = T.scheme.tab_bar end
config.command_palette_bg_color = T.palette_ui.bg_alt
config.command_palette_fg_color = T.palette_ui.accent2
config.command_palette_rows = 12
config.char_select_bg_color = T.palette_ui.bg_alt
config.char_select_fg_color = T.palette_ui.accent2

-- Barra de status à direita: workspace + hora (atualiza a cada 2s; só redesenha se mudar)
config.status_update_interval = 2000

local last_status = {}
-- calcula e aplica o status à direita; usa as cores do tema em prévia (seletor) quando houver
refresh_status = function(window)
  local id = window:window_id()
  local PT = SW and SW.preview_data and SW.preview_data() or nil
  local a = ((PT and PT.scheme) or T.scheme).ansi or {}
  local a1 = (PT and PT.accent1) or T.accent1
  local a2 = (PT and PT.accent2) or T.accent2
  local text = wezterm.format {
    { Foreground = { Color = a[5] or a2 } },
    { Text = '󰒋 ' .. window:active_workspace() .. '  ' },
    { Foreground = { Color = a[2] or a1 } },
    { Text = '│ ' },
    { Foreground = { Color = a[7] or a2 } },
    { Attribute = { Intensity = 'Bold' } },
    { Text = '󰥔 ' .. wezterm.strftime('%H:%M') .. '  ' },
  }
  if last_status[id] ~= text then
    last_status[id] = text
    window:set_right_status(text)
  end
end

wezterm.on('update-status', function(window, pane) refresh_status(window) end)

return config
