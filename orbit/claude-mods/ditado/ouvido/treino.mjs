// Treino do controle de texto por voz: o microfone é do `ouvido`, as regras são as mesmas do mod `ditado`.
// Nada é enviado a lugar nenhum. Uso: node treino.mjs   (--texto lê frases digitadas, sem microfone)
import { spawn } from 'node:child_process'
import { appendFileSync, existsSync, mkdirSync, readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { dirname, join } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'

import { apply, commands, organize } from '../hooks/engine.ts'

const here = dirname(fileURLToPath(import.meta.url))
const read = path => (existsSync(path) ? JSON.parse(readFileSync(path, 'utf8')) : {})
const mine = name => join(homedir(), '.config/regolith/configuracoes', name)
const words = { ...read(join(here, '../ditado.json')), ...read(mine('ditado.json')) }
const config = { ...read(join(here, 'ouvido.json')), ...read(mine('ouvido.json')) }

// Só texto (nunca áudio): é o que usamos para ajustar o que não pegou.
const log = join(homedir(), '.local/share/ouvido/treino.log')
mkdirSync(dirname(log), { recursive: true })

let text = ''
let cursor = 0
let previous = ''
let isRecording = false
let heard = ''
let did = ''
let status = 'carregando o modelo...'
const sent = []

const paint = (color, value) => `\x1b[${color}m${value}\x1b[0m`

function draw() {
  const box = isRecording ? text.slice(0, cursor) + paint('7', text[cursor] ?? ' ') + text.slice(cursor + 1) : text
  const lines = [
    paint('1;35', 'TREINO DE VOZ') + paint('2', `   "${config.gravar}" começa · "${config.enviar}" envia · Ctrl+C sai`),
    '',
    isRecording ? paint('1;31', '● GRAVANDO') : paint('2', `○ esperando você dizer "${config.gravar}"`),
    paint('2', status),
    '',
    paint('36', 'caixa:'),
    box || paint('2', '(vazia)'),
    '',
    paint('32', 'como vai ficar:'),
    text ? organize(text, words, true) : paint('2', '(vazio)'),
    '',
    paint('2', `ouvi: ${heard ? `«${heard}»` : '-'}`),
    paint('33', `fiz: ${did || '-'}`),
    ...(sent.length ? ['', paint('2', 'enviados:'), ...sent.slice(-3).map(s => paint('2', `> ${s}`))] : []),
  ]
  process.stdout.write(`${process.stdout.isTTY ? '\x1b[2J\x1b[H' : '\n'}${lines.join('\n')}\n`)
}

const escape = word => word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
const startWord = new RegExp(`^\\W*${escape(config.gravar)}(?![\\p{L}])[\\s,.!;:]*`, 'iu')
const sendWord = new RegExp(`[\\s,;]*(?<![\\p{L}])${escape(config.enviar)}[\\s.!]*$`, 'iu')

// Uma frase entra onde está o cursor; os comandos no fim dela agem na hora.
function type(phrase) {
  const head = text.slice(0, cursor)
  const tail = text.slice(cursor)
  const typed = head + (head && !/\s$/.test(head) ? ' ' : '') + phrase
  const draft = typed + (tail && !/^\s/.test(tail) ? ' ' : '') + tail
  const { actions } = commands(typed, words)
  const edit = apply(draft, words, previous, typed.length)
  if (!actions.includes('desfazer')) previous = text
  text = edit ? edit.text : draft
  cursor = edit ? edit.cursor : typed.length
  did = edit ? `comando: ${actions.join(', ')}` : organize(text, words, true) === text ? 'escrevi' : 'escrevi e organizei'
}

function hear(phrase) {
  heard = phrase
  let rest = phrase
  if (!isRecording) {
    if (!startWord.test(rest)) {
      did = 'ignorei: não está gravando'
      return
    }
    isRecording = true
    did = 'comecei a gravar'
    rest = rest.replace(startWord, '')
  }
  const isSending = sendWord.test(rest)
  if (isSending) rest = rest.replace(sendWord, '')
  if (rest.trim()) type(rest.trim())
  if (isSending) {
    if (text) sent.push(organize(text, words, true))
    text = previous = ''
    cursor = 0
    isRecording = false
    did = 'enviei (aqui é só treino) e parei de gravar'
  }
}

function onPhrase(phrase) {
  if (!phrase.trim()) return
  hear(phrase.trim())
  appendFileSync(log, `${new Date().toISOString()}\t${heard}\t${did}\n`)
  draw()
}

if (process.argv.includes('--texto')) {
  status = 'modo digitado: cada linha vale como uma frase falada'
  draw()
  createInterface({ input: process.stdin }).on('line', onPhrase)
} else {
  const ear = spawn(join(here, 'ouvido.sh'), ['--silencio', '600'])
  let error = ''
  createInterface({ input: ear.stdout }).on('line', onPhrase)
  createInterface({ input: ear.stderr }).on('line', line => {
    if (line === '[ouvindo]') status = 'ouvindo você...'
    else if (line.startsWith('[')) status = line.slice(1, -1)
    else if (line.startsWith('pode falar')) status = 'microfone aberto, pode falar'
    else {
      error = line
      return
    }
    draw()
  })
  ear.on('close', code => {
    console.log(code ? `o ouvido parou: ${error}` : 'o ouvido desligou por silêncio')
    process.exit(code ?? 0)
  })
  process.on('SIGINT', () => ear.kill('SIGINT'))
  draw()
}
