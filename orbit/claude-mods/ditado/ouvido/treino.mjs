// Treino do controle de texto por voz: o microfone é do `ouvido`, as regras são as mesmas do mod `ditado`.
// Nada é enviado a lugar nenhum. Uso: node treino.mjs   (--texto lê frases digitadas, sem microfone)
import { spawn } from 'node:child_process'
import { appendFileSync, existsSync, mkdirSync, readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { dirname, join } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'

import { hear, organize } from '../hooks/engine.ts'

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

function hearPhrase(phrase) {
  heard = phrase
  const next = hear({ text, cursor, previous, isRecording }, phrase, words, config)
  ;({ text, cursor, previous, isRecording, did } = next)
  if (next.send) sent.push(next.send)
}

function onPhrase(phrase) {
  if (!phrase.trim()) return
  hearPhrase(phrase.trim())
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
