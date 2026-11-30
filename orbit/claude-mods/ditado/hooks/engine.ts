// The voice engine: reserved words in, text and cursor out. No Claude API here.

export type Words = {
  topico: string[]
  subtopico: string[]
  quebra: string[]
  // Before a reserved word, these mean it is being talked about: "o breakline".
  artigos: string[]
  inicio: string[]
  fim: string[]
  apagarPalavra: string[]
  apagarLinha: string[]
  apagarTudo: string[]
  desfazer: string[]
  // They wrap what follows, up to the next punctuation: "entre aspas WSL".
  aspas: string[]
  parenteses: string[]
  colchetes: string[]
  destaque: string[]
  interrogacao: string[]
  exclamacao: string[]
  virgula: string[]
  esquerda: string[]
  direita: string[]
  // Seconds of stillness before a command writes to the box.
  espera?: number
}

const NUMBERS = ['um', 'dois', 'três', 'quatro', 'cinco', 'seis', 'sete', 'oito', 'nove', 'dez']
const ALIASES: Record<string, number> = { uma: 1, duas: 2, tres: 3 }
// How dictation spells a letter said on its own.
const LETTERS: Record<string, string> = {
  a: 'A', á: 'A', b: 'B', bê: 'B', c: 'C', cê: 'C', d: 'D', dê: 'D', e: 'E', é: 'E', f: 'F', efe: 'F',
  g: 'G', gê: 'G', h: 'H', agá: 'H',
}

const quote = (w: string) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
const alternatives = (list: string[]) => [...list].sort((a, b) => b.length - a.length).map(quote).join('|')

// "o breakline" talks about the word; "item a breakline" says it: that "a" is a letter.
function isTalkedAbout(before: string, words: Words): boolean {
  const previous = /(\p{L}+)[ \t]*$/u.exec(before)?.[1]?.toLowerCase()
  if (!previous || !words.artigos.includes(previous)) return false
  const named = alternatives([...words.topico, ...words.subtopico])
  return !new RegExp(String.raw`(?:${named})\s+${previous}[ \t]*$`, 'iu').test(before)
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

const WRAPS = [
  ['aspas', '"', '"'],
  ['parenteses', '(', ')'],
  ['colchetes', '[', ']'],
  ['destaque', '`', '`'],
] as const

export function symbols(draft: string, words: Words): string {
  const said = (list: string[]) => String.raw`(?<![\p{L}'"\x60-])(?:${alternatives(list)})(?![\p{L}'"\x60-])`
  let text = draft
  for (const [kind, open, close] of WRAPS) {
    if (!words[kind]?.length) continue
    const pattern = new RegExp(String.raw`${said(words[kind])}[ \t]*[,:.]?[ \t]*([^.,;:!?\n]+)`, 'giu')
    text = text.replace(pattern, (whole: string, content: string, at: number) =>
      isTalkedAbout(text.slice(0, at), words) ? whole : `${open}${content.trim()}${close}`,
    )
  }
  for (const [list, mark] of [[words.interrogacao, '?'], [words.exclamacao, '!'], [words.virgula, ',']] as const) {
    if (!list?.length) continue
    const pattern = new RegExp(String.raw`[ \t]*[,.;]?[ \t]*${said(list)}[ \t]*[.,;!?]*`, 'giu')
    text = text.replace(pattern, (whole: string, at: number) => {
      const before = text.slice(0, at)
      return isTalkedAbout(`${before}${whole.slice(0, whole.search(/\p{L}/u))}`, words) ? whole : mark
    })
  }
  return text
}

export function organize(spoken: string, words: Words, isFinal = false): string {
  const draft = symbols(spoken, words)
  const values = [...Object.keys(LETTERS), ...NUMBERS, ...Object.keys(ALIASES), String.raw`\d+`]
    .sort((a, b) => b.length - a.length)
    .join('|')
  // A marker already written, a line break, or a command: "tópico 2", "novo item".
  // A break word between quotes is being talked about, not said.
  const token = new RegExp(
    String.raw`(?<written>(?<![\p{L}\p{N}.])(?<at>\d+)(?:\.(?<atLetter>[A-Z]))?->)` +
      String.raw`|(?<brk>(?<![\p{L}\p{N}'"\x60-])(?:${alternatives(words.quebra)})(?![\p{L}\p{N}'"\x60-])[ \t]*[.,;:!?]*)` +
      String.raw`|(?<![\p{L}\p{N}-])(?:(?<next>${NEXT})\s+)?(?<word>${alternatives([...words.subtopico, ...words.topico])})` +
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
    if (isTalkedAbout(draft.slice(0, m.index), words)) continue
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

export type Action = 'inicio' | 'fim' | 'apagarPalavra' | 'apagarLinha' | 'apagarTudo' | 'desfazer' | 'esquerda' | 'direita'
const ACTIONS: Action[] = ['inicio', 'fim', 'apagarPalavra', 'apagarLinha', 'apagarTudo', 'desfazer', 'esquerda', 'direita']

export type Edit = { text: string; cursor: number }

const tidy = (text: string) => text.replace(/[\s,;]+$/, '')

// Commands said last. One word ("end") must be said on its own: after a pause,
// punctuation or capitalized. Two words ("delete all") are unmistakable anywhere.
export function commands(draft: string, words: Words): { text: string; actions: Action[] } {
  // Dictation may put punctuation between the words, or glue them together.
  const all = alternatives(ACTIONS.flatMap(action => words[action])).replace(/ /g, '[\\s,.-]*')
  const key = (text: string) => text.toLowerCase().replace(/[\s,.-]/g, '')
  const pattern = new RegExp(String.raw`(?<![\p{L}\p{N}'"-])(${all})[ \t]*[.!,]*\s*$`, 'iu')
  const actions: Action[] = []
  let text = draft
  for (let m = pattern.exec(text); m; m = pattern.exec(text)) {
    const before = text.slice(0, m.index)
    const said = key(m[1]!)
    const action = ACTIONS.find(a => words[a].some(w => key(w) === said))!
    const isAlone = words[action].some(w => key(w) === said && w.includes(' ')) || !before.trim() || /(?:[.!?,;:]|\n)[ \t]*$/.test(before) || /^\p{Lu}/u.test(m[1]!)
    if (!isAlone || isTalkedAbout(before, words)) break
    actions.unshift(action)
    text = tidy(before)
  }
  return { text, actions }
}

function dropWord(text: string): string {
  return tidy(tidy(text).replace(/\S+$/, ''))
}

// A "line" is what was said last: after a line break, a sentence or a topic word.
function dropLine(text: string, words: Words): string {
  const body = tidy(text).replace(/[.!?:]+$/, '')
  const starts = [body.lastIndexOf('\n'), ...[...body.matchAll(/[.!?](?=\s)/g)].map(m => m.index + 1)]
  const named = new RegExp(String.raw`(?<![\p{L}-])(?:${alternatives([...words.topico, ...words.subtopico])})(?![\p{L}])`, 'giu')
  for (const m of body.matchAll(named)) starts.push(m.index)
  return tidy(body.slice(0, Math.max(0, ...starts)))
}

// What the box should become once the commands before the cursor are carried out.
// Dictation lands at the cursor, so what follows it is kept as it is.
export function apply(draft: string, words: Words, previous?: string, at = draft.length): Edit | undefined {
  const { text: said, actions } = commands(draft.slice(0, at), words)
  if (!actions.length) return
  let tail = draft.slice(at)
  let head = said
  const whole = () => head + (head && tail && !/^\s/.test(tail) ? ' ' : '') + tail
  let cursor: number | undefined
  for (const action of actions) {
    if (action === 'inicio') cursor = 0
    else if (action === 'fim') cursor = whole().length
    else if (action === 'esquerda') cursor = Math.max(0, (cursor ?? head.length) - 1)
    else if (action === 'direita') cursor = Math.min(whole().length, (cursor ?? head.length) + 1)
    else {
      cursor = undefined
      if (action === 'apagarPalavra') head = dropWord(head)
      else if (action === 'apagarLinha') head = dropLine(head, words)
      else if (action === 'apagarTudo') head = tail = ''
      else if (previous !== undefined) {
        head = previous
        tail = ''
      }
    }
  }
  return { text: whole(), cursor: cursor ?? head.length }
}

export type Session = { text: string; cursor: number; previous: string; isRecording: boolean }
export type Keys = { gravar: string; enviar: string }
export type Heard = Session & { did: string; send?: string }

// A phrase lands at the cursor; the commands at its end act at once.
function type(state: Session, phrase: string, words: Words): Heard {
  const head = state.text.slice(0, state.cursor)
  const tail = state.text.slice(state.cursor)
  const typed = head + (head && !/\s$/.test(head) ? ' ' : '') + phrase
  const draft = typed + (tail && !/^\s/.test(tail) ? ' ' : '') + tail
  const { actions } = commands(typed, words)
  const edit = apply(draft, words, state.previous, typed.length)
  const text = edit ? edit.text : draft
  const did = actions.length
    ? `comando: ${actions.join(', ')}`
    : organize(text, words, true) === text ? 'escrevi' : 'escrevi e organizei'
  return {
    text,
    cursor: edit ? edit.cursor : typed.length,
    previous: actions.includes('desfazer') ? state.previous : state.text,
    isRecording: true,
    did,
  }
}

// What follows a trigger such as "record on note", however its words are joined.
export function afterTrigger(phrase: string, trigger: string): string | undefined {
  if (!trigger?.trim()) return
  const words = trigger.trim().split(/[\s-]+/).map(quote).join('[\\s,.-]*')
  const m = new RegExp(`^\\W*${words}(?![\\p{L}])[\\s,.!;:]*`, 'iu').exec(phrase)
  return m ? phrase.slice(m[0].length) : undefined
}

// One phrase of the open microphone: "record" starts, "finish" sends.
export function hear(state: Session, phrase: string, words: Words, keys: Keys): Heard {
  let rest = phrase
  let next: Heard = { ...state, did: '' }
  if (!state.isRecording) {
    const start = new RegExp(`^\\W*${quote(keys.gravar)}(?![\\p{L}])[\\s,.!;:]*`, 'iu')
    if (!start.test(rest)) return { ...next, did: 'ignorei: não está gravando' }
    next = { ...next, isRecording: true, did: 'comecei a gravar' }
    rest = rest.replace(start, '')
  }
  const send = new RegExp(`[\\s,;]*(?<![\\p{L}])${quote(keys.enviar)}[\\s.!]*$`, 'iu')
  const isSending = send.test(rest)
  if (isSending) rest = rest.replace(send, '')
  if (rest.trim()) next = type(next, rest.trim(), words)
  if (!isSending) return next
  return {
    text: '',
    cursor: 0,
    previous: '',
    isRecording: false,
    did: 'enviei e parei de gravar',
    send: next.text ? organize(next.text, words, true) : undefined,
  }
}
