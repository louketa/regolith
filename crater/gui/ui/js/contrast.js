// garante texto legível em qualquer paleta: clareia/escurece só as cores de TEXTO até o contraste mínimo (WCAG) contra os fundos
(() => {
  const parse = (hex) => {
    const m = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec((hex || '').trim());
    if (!m) return null;
    let s = m[1];
    if (s.length === 3) s = [...s].map((c) => c + c).join('');
    return [0, 2, 4].map((i) => parseInt(s.slice(i, i + 2), 16));
  };
  const hex = (rgb) => '#' + rgb.map((v) => Math.round(Math.max(0, Math.min(255, v))).toString(16).padStart(2, '0')).join('');
  const lum = (rgb) => {
    const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4));
    return 0.2126 * f(rgb[0]) + 0.7152 * f(rgb[1]) + 0.0722 * f(rgb[2]);
  };
  const ratio = (a, b) => {
    const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
    return (x + 0.05) / (y + 0.05);
  };
  const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);

  // leva `color` em direção a `toward` até ter `min` de contraste contra todos os fundos
  function ensure(color, bgs, min, toward) {
    let c = color;
    for (let i = 0; i < 40 && Math.min(...bgs.map((b) => ratio(c, b))) < min; i++) c = mix(c, toward, 0.06);
    return c;
  }

  // devolve só o que mudou: { fg, dim, subtle, x_accent1, x_accent2, x_green, x_yellow, x_red, x_blue, accent_fg }
  function fix(colors, kind) {
    const bgs = ['bg', 'bg_alt', 'bg_deep'].map((k) => parse(colors[k])).filter(Boolean);
    if (!bgs.length) return {};
    const toward = kind === 'light' ? [0, 0, 0] : [255, 255, 255];
    const out = {};
    const want = { fg: 11, subtle: 7.5, dim: 5 };
    for (const [k, min] of Object.entries(want)) {
      const c = parse(colors[k]);
      if (c) out[k] = hex(ensure(c, bgs, min, toward));
    }
    // variantes de cor para TEXTO (chips, avisos, item ativo): mesmas cores, com contraste de leitura
    for (const k of ['accent1', 'accent2', 'green', 'yellow', 'red', 'blue']) {
      const c = parse(colors[k]);
      if (c) out['x_' + k] = hex(ensure(c, bgs, 4.8, toward));
    }
    // texto sobre o fundo de destaque (botão primário): a opção que mais contrasta
    const accent = parse(colors.accent2);
    if (accent) {
      const options = [...bgs, parse(out.fg || colors.fg), [0, 0, 0], [255, 255, 255]].filter(Boolean);
      out.accent_fg = hex(options.slice(0, -2).find((o) => ratio(o, accent) >= 4.5) || options.reduce((a, b) => (ratio(b, accent) > ratio(a, accent) ? b : a)));
    }
    return out;
  }
  const api = { parse, ratio, fix };
  if (typeof module !== 'undefined') module.exports = api;
  else window.Contrast = api;
})();
