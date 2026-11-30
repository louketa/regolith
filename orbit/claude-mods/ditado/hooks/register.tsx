import type { EngineInterface, Register, Timer } from 'claude-code'

export type Words = { topico: string[]; subtopico: string[]; quebra: string[]; inicio: string[]; fim: string[] }

const NUMBERS = ['um', 'dois', 'três', 'quatro', 'cinco', 'seis', 'sete', 'oito', 'nove', 'dez']
const ALIASES: Record<string, number> = { uma: 1, duas: 2, tres: 3 }
// How dictation spells a letter said on its own.
const LETTERS: Record<string, string> = {
  a: 'A', á: 'A', b: 'B', bê: 'B', c: 'C', cê: 'C', d: 'D', dê: 'D', e: 'E', é: 'E', f: 'F', efe: 'F',
  g: 'G', gê: 'G', h: 'H', agá: 'H',
}

const NEXT = String.raw`(?:novo|nova|próximo|próxima|proximo)`

function toNumber(word: string): number {
  const lower = word.toLowerCase()
  return Number(lower) || ALIASES[lower] || NUMBERS.indexOf(lower) + 1
}

const LINE = /^(?:\d+|  \d+\.[A-Z])->/

// A line is finished once another marker follows it, or when the text is sent:
// a topic with subtopics ends with ":", anything else with ".".
function punctuate(text: string, isFinal: boolean): string {
  const lines = text.split('\n')
  let isItem = false
  let isTopic = false
  return lines
    .map((line, i) => {
      if (LINE.test(line)) {
        isItem = true
        isTopic = !line.startsWith(' ')
      } else if (line.trim() && !line.startsWith('    ')) isItem = false
      if (!isItem || !line.trim() || /->\s*$/.test(line)) return line
      const after = lines.slice(i + 1).find(l => l.trim())
      if (!(after === undefined ? isFinal : LINE.test(after))) return line
      const opens = isTopic && after !== undefined && after.startsWith('  ')
      const body = line.trimEnd()
      if (opens) return `${body.replace(/[.:]$/, '')}:`
      return /[.:!?]$/.test(body) ? body : `${body}.`
    })
    .join('\n')
}

export function organize(draft: string, words: Words, isFinal = false): string {
  const escape = (list: string[]) =>
    [...list].sort((a, b) => b.length - a.length).map(w => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')
  const values = [...Object.keys(LETTERS), ...NUMBERS, ...Object.keys(ALIASES), String.raw`\d+`]
    .sort((a, b) => b.length - a.length)
    .join('|')
  // A marker already written, a line break, or a command: "tópico 2", "novo item".
  // A break word between quotes is being talked about, not said.
  const token = new RegExp(
    String.raw`(?<written>(?<![\p{L}\p{N}.])(?<at>\d+)(?:\.(?<atLetter>[A-Z]))?->)` +
      String.raw`|(?<brk>(?<![\p{L}\p{N}'"\x60-])(?:${escape(words.quebra)})(?![\p{L}\p{N}'"\x60-])[ \t]*[.,;:!?]*)` +
      String.raw`|(?<![\p{L}\p{N}-])(?:(?<next>${NEXT})\s+)?(?<word>${escape([...words.subtopico, ...words.topico])})` +
      String.raw`(?:\s+(?<value>${values}))?(?![\p{L}\p{N}])[ \t]*[.,:;!?-]*`,
    'giu',
  )
  const isSub = (word: string) => words.subtopico.some(w => w.toLowerCase() === word.toLowerCase())

  let topic = 0
  let letter = 0
  let out = ''
  let last = 0
  let isAfterMarker = false
  // Where the text of the current item starts: broken lines line up under it.
  let indent = 0

  const add = (text: string) => {
    const piece = isAfterMarker ? text.trimStart().replace(/^\p{Ll}/u, c => c.toUpperCase()) : text
    out += piece
    if (piece.trim()) isAfterMarker = false
  }

  for (const m of draft.matchAll(token)) {
    const g = m.groups!
    if (g.written) {
      topic = Number(g.at)
      letter = g.atLetter ? g.atLetter.charCodeAt(0) - 64 : 0
      indent = (g.atLetter ? 2 : 0) + m[0].length + 1
      continue
    }
    if (g.brk) {
      add(draft.slice(last, m.index))
      out = out.replace(/[ \t,;]+$/, '') + `\n${' '.repeat(indent)}`
      isAfterMarker = true
      last = m.index + m[0].length
      continue
    }
    const sub = isSub(g.word!)
    const before = draft.slice(0, m.index).trimEnd()
    const isCommand =
      !before || /[.,:;!?>]$|\n[ \t]*$/.test(draft.slice(0, m.index).replace(/[ \t]+$/, '')) ||
      /^\p{Lu}/u.test(m[0]) || /^sub/i.test(g.word!)
    if (!isCommand) continue

    let marker: string
    if (sub) {
      const said = g.value ? LETTERS[g.value.toLowerCase()] : undefined
      if (!said && !g.next) continue
      letter = said ? said.charCodeAt(0) - 64 : letter + 1
      topic ||= 1
      marker = `  ${topic}.${String.fromCharCode(64 + letter)}->`
    } else {
      const said = g.value ? toNumber(g.value) : 0
      if (!said && !g.next) continue
      topic = said || topic + 1
      letter = 0
      marker = `${topic}->`
    }

    add(draft.slice(last, m.index))
    out = out.replace(/[\s,;]+$/, '')
    out += `${out ? '\n' : ''}${marker} `
    indent = marker.length + 1
    isAfterMarker = true
    last = m.index + m[0].length
  }
  if (!last) return punctuate(draft, isFinal)
  add(draft.slice(last))
  return punctuate(isFinal ? out.trimEnd() : out, isFinal)
}

// "Home" or "End" said last, on its own: where the cursor goes, without the word.
export function jump(draft: string, words: Words): { text: string; cursor: number } | undefined {
  const all = [...words.inicio, ...words.fim].map(w => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')
  const m = new RegExp(String.raw`(?<![\p{L}\p{N}'"-])(${all})[ \t]*[.!,]*\s*$`, 'iu').exec(draft)
  if (!m) return
  const before = draft.slice(0, m.index)
  const isAlone = !before.trim() || /(?:[.!?,;:]|\n)[ \t]*$/.test(before) || /^\p{Lu}/u.test(m[1]!)
  if (!isAlone) return
  const text = before.replace(/[\s,;]+$/, '')
  const isStart = words.inicio.some(w => w.toLowerCase() === m[1]!.toLowerCase())
  return { text, cursor: isStart ? 0 : text.length }
}

// The shipped words, replaced by the person's own file where it has them.
async function words($: EngineInterface): Promise<Words> {
  const own = JSON.parse(await $.fs.read(`${$.plugin.root}/ditado.json`)) as Words
  try {
    const path = `${await $.env.get('HOME')}/.config/regolith/configuracoes/ditado.json`
    return { ...own, ...(JSON.parse(await $.fs.read(path)) as Partial<Words>) }
  } catch {
    return own
  }
}

// The box is never rewritten while it is being filled: writing to it stops the
// microphone. The organized text is shown above it and swapped in on send.
let preview: string | undefined

async function show($: EngineInterface, draft: string) {
  const text = organize(draft, await words($), true)
  const next = text === draft ? undefined : text
  if (next === preview) return
  preview = next
  $.ui.invalidate('ui.render')
}

// A command is acted on once the box has been still: "home page" is not "home".
let jumping: Timer | undefined

export const register: Register = on => {
  on('prompt.change', async ($, e, next) => {
    const result = await next(e)
    await show($, e.text)
    // Dictation is the 'engine' kind; typed or recalled text never moves the cursor.
    jumping?.cancel()
    if (e.origin.kind === 'engine' && jump(e.text, await words($))) {
      jumping = $.clock.after(700, () => {
        void (async () => {
          const move = jump((await $.prompt.read()).text, await words($))
          if (move) await $.prompt.fill(move)
        })()
      })
    }
    return result
  })

  on('prompt.edit', async ($, e, next) => {
    const box = await next(e)
    await show($, box.text)
    return box
  })

  on('prompt.submit', async ($, e, next) => {
    const text = organize(e.text, await words($), true)
    await show($, '')
    return next({ ...e, text })
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    if (preview === undefined || e.props.hasSurvey) return next(e)
    const { Box, Text } = $.ui.resolve(e)
    return (
      <Box flexDirection="column">
        {await next(e)}
        <Text dimColor>vai ser enviado assim (Enter):</Text>
        <Text color="success">{preview}</Text>
      </Box>
    )
  })
}
