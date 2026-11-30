import type { Register } from 'claude-code'

// Theme keys follow the active Claude Code theme; with an "ansi" theme they are
// the terminal palette, so `theme set` recolors them too.
const STYLE = {
  topic: { color: 'autoAccept', bold: true },
  pr: { color: 'merged', bold: true, underline: true },
  url: { color: 'suggestion', underline: true },
  code: { color: 'permission' },
  file: { color: 'planMode' },
  tech: { color: 'planMode', bold: true },
  jargon: { color: 'ide' },
  number: { color: 'warning' },
  good: { color: 'success', bold: true },
  bad: { color: 'error', bold: true },
  warn: { color: 'warning', bold: true },
} as const

type Kind = keyof typeof STYLE
export type Run = { text: string; kind?: Kind; bold?: boolean; italic?: boolean }

// Word lists come from palavras.json; the patterns below are the engine.
export type Words = { tech: string[]; jargao: string[] }
type Rule = [Kind, RegExp]

const EDGE = String.raw`[\p{L}\p{N}_-]`

function words(list: string[], suffix = ''): string | null {
  const alternatives = [...list]
    .sort((a, b) => b.length - a.length)
    .map(w => w.replace(/[.*+?^${}()|[\]\\\/]/g, '\\$&'))
  return alternatives.length ? `(?<!${EDGE})(?:${alternatives.join('|')})${suffix}(?!${EDGE})` : null
}

// Order matters: at the same position the first rule wins.
function rules(list: Words): Rule[] {
  const sources: [Kind, string | null, string][] = [
    ['url', String.raw`https?:\/\/[^\s)>\]]+[^\s)>\].,;:]`, 'giu'],
    ['topic', String.raw`(?<![\p{L}\p{N}.])\d+(?:\.[A-Za-z\d]+)*\s?(?:->|→)`, 'gu'],
    ['pr', String.raw`(?:(?<!\p{L})(?:PR|MR|issue|task)\s*)?#\d+`, 'giu'],
    // "sem erro" and friends must win over the plain "erro" below.
    ['good', String.raw`(?<!\p{L})(?:sem|nenhum|zero|n[ãa]o deu)\s+(?:erros?|falhas?)(?!\p{L})`, 'giu'],
    ['warn', String.raw`(?<!\p{L})(?:n[ãa]o\s+(?:testei|verifiquei|conferi|rodei)|aten[çc][ãa]o|cuidado|importante|risco|aviso|ficou de fora|pendente)(?!\p{L})|⚠️?`, 'giu'],
    ['bad', String.raw`(?<!\p{L})(?:erros?|falhou|falharam|falhas?|quebrou|quebrado|bugs?|failed|error)(?!\p{L})|[✗❌]`, 'giu'],
    ['good', String.raw`(?<!\p{L})(?:passa(?:m|ram|ndo)?|passou|funciona(?:ndo)?|funcionou|limpo|corrigid[oa]s?|resolvid[oa]s?|pronto|mergead[oa]|ok|clean|passed)(?!\p{L})|[✓✔✅]`, 'giu'],
    ['file', String.raw`(?<![\p{L}\p{N}])(?:~|\.{1,2})?[\w.-]*\/[\w./-]*\.\w+|(?<![\p{L}\p{N}])[\w-]+(?:\.[\w-]+)*\.(?:tsx?|jsx?|vue|rs|py|php|lua|md|json|toml|ya?ml|sh|css|html|sql)(?![\p{L}\p{N}])`, 'gu'],
    ['tech', words(list.tech), 'gu'],
    ['jargon', words(list.jargao, 's?'), 'giu'],
    ['file', String.raw`(?<![\p{L}\p{N}])[a-z]+[A-Z][A-Za-z\d]*(?![\p{L}\p{N}])`, 'gu'],
    ['number', String.raw`(?<![\p{L}\p{N}_])\d+(?:[.,:]\d+)*(?:%|ms|s|min|m|h|k|GB|MB|KB)?(?![\p{L}\p{N}_])`, 'gu'],
  ]
  return sources.flatMap(([kind, source, flags]): Rule[] => (source ? [[kind, new RegExp(source, flags)]] : []))
}

function paint(list: Rule[], text: string, style: Omit<Run, 'text'>): Run[] {
  const found = list
    .flatMap(([kind, pattern], order) =>
      [...text.matchAll(pattern)].map(m => ({ kind, order, from: m.index, to: m.index + m[0].length })),
    )
    .sort((a, b) => a.from - b.from || a.order - b.order)

  const runs: Run[] = []
  let last = 0
  for (const { kind, from, to } of found) {
    if (from < last) continue
    if (from > last) runs.push({ ...style, text: text.slice(last, from) })
    runs.push({ ...style, text: text.slice(from, to), kind })
    last = to
  }
  if (last < text.length) runs.push({ ...style, text: text.slice(last) })
  return runs
}

const INLINE = /(`+)(.+?)\1|\*\*(.+?)\*\*|\[([^\]]+)\]\(([^)\s]+)\)|(?<![\w*])\*(?!\s)([^*]+?)(?<!\s)\*(?![\w*])/g

export function compile(list: Words) {
  const all = rules(list)

  function inline(text: string, style: Omit<Run, 'text'> = {}): Run[] {
    const runs: Run[] = []
    let last = 0
    for (const m of text.matchAll(INLINE)) {
      runs.push(...paint(all, text.slice(last, m.index), style))
      const [whole, , code, bold, label, href, italic] = m
      if (code !== undefined) runs.push({ ...style, text: code, kind: /^#\d+$/.test(code) ? 'pr' : 'code' })
      else if (bold !== undefined) runs.push(...inline(bold, { ...style, bold: true }))
      else if (label !== undefined) runs.push(...paint(all, label, style), { text: ' (' }, { text: href!, kind: 'url' }, { text: ')' })
      else runs.push(...inline(italic!, { ...style, italic: true }))
      last = m.index + whole.length
    }
    runs.push(...paint(all, text.slice(last), style))
    return runs
  }

  // Same rules over the raw draft: offsets must match what is typed.
  function decorate(draft: string) {
    let start = 0
    return paint(all, draft, {}).flatMap(run => {
      const from = start
      start += run.text.length
      return run.kind ? [{ start: from, end: start, ...STYLE[run.kind] }] : []
    })
  }

  return { inline, decorate }
}

export type Block =
  | { type: 'raw'; text: string }
  | { type: 'blank' }
  | { type: 'heading'; text: string }
  | { type: 'item'; indent: number; marker: string; text: string }
  | { type: 'line'; text: string }

// Code fences and tables go to the engine's own markdown; the rest is painted.
export function blocks(markdown: string): Block[] {
  const lines = markdown.replace(/\r/g, '').split('\n')
  const out: Block[] = []
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!
    const fence = /^\s*(`{3,}|~{3,})/.exec(line)
    if (fence) {
      const raw = [line]
      while (++i < lines.length) {
        raw.push(lines[i]!)
        if (lines[i]!.trim().startsWith(fence[1]!)) break
      }
      out.push({ type: 'raw', text: raw.join('\n') })
    } else if (/^\s*\|/.test(line)) {
      const raw = [line]
      while (/^\s*\|/.test(lines[i + 1] ?? '')) raw.push(lines[++i]!)
      out.push({ type: 'raw', text: raw.join('\n') })
    } else if (!line.trim()) {
      out.push({ type: 'blank' })
    } else {
      const heading = /^#{1,6}\s+(.*)$/.exec(line)
      const item = /^(\s*)([-*+]|\d+\.)\s+(.*)$/.exec(line)
      if (heading) out.push({ type: 'heading', text: heading[1]! })
      else if (item) out.push({ type: 'item', indent: item[1]!.length, marker: item[2]!, text: item[3]! })
      else out.push({ type: 'line', text: line })
    }
  }
  return out
}

// The shipped lists plus the person's own file; a missing or broken file adds nothing.
async function load(read: (path: string) => Promise<string>, paths: string[]) {
  const list: Words = { tech: [], jargao: [] }
  for (const path of paths) {
    try {
      const more = JSON.parse(await read(path)) as Partial<Words>
      list.tech.push(...(more.tech ?? []))
      list.jargao.push(...(more.jargao ?? []))
    } catch {}
  }
  return compile(list)
}

export const register: Register = on => {
  let painter: ReturnType<typeof load> | undefined

  on('prompt.edit', async ($, e, next) => {
    const box = await next(e)
    painter ??= load(path => $.fs.read(path), [
      `${$.plugin.root}/palavras.json`,
      `${await $.env.get('HOME')}/.config/regolith/configuracoes/cores.json`,
    ])
    return { ...box, decorations: [...(box.decorations ?? []), ...(await painter).decorate(box.text)] }
  })

  on('ui.render', { component: 'AssistantMessage' }, async ($, e, next) => {
    if (e.surface !== 'terminal') return next(e)
    const { Box, Text, Markdown } = $.ui.resolve(e)
    painter ??= load(path => $.fs.read(path), [
      `${$.plugin.root}/palavras.json`,
      `${await $.env.get('HOME')}/.config/regolith/configuracoes/cores.json`,
    ])
    const { inline } = await painter

    const spans = (text: string) =>
      inline(text).map(run => {
        const style = run.kind ? STYLE[run.kind] : {}
        return (
          <Text {...style} bold={Boolean(run.bold || ('bold' in style && style.bold))} italic={run.italic}>
            {run.text}
          </Text>
        )
      })

    const rows = blocks(e.props.text).map(block => {
      if (block.type === 'raw') return <Markdown text={block.text} />
      if (block.type === 'blank') return <Text> </Text>
      if (block.type === 'heading') {
        return (
          <Text color="autoAccept" bold>
            {block.text.replace(/[*`]/g, '')}
          </Text>
        )
      }
      if (block.type === 'line') return <Text>{spans(block.text)}</Text>
      return (
        <Box flexDirection="row" paddingLeft={block.indent}>
          <Box flexShrink={0}>
            <Text color="autoAccept">{block.marker} </Text>
          </Box>
          <Box flexShrink={1}>
            <Text>{spans(block.text)}</Text>
          </Box>
        </Box>
      )
    })

    return (
      <Box flexDirection="row" marginTop={1}>
        <Box width={2} flexShrink={0}>
          <Text>{e.props.isFirstOfReply ? '●' : ' '}</Text>
        </Box>
        <Box flexDirection="column" flexGrow={1} flexShrink={1}>
          {rows}
        </Box>
      </Box>
    )
  })
}
