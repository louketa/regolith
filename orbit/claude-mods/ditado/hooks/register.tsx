import type { EngineInterface, Register, Timer } from 'claude-code'

import { afterTrigger, apply, commands, hear, organize } from './engine'
import type { Keys, Session, Words } from './engine'
import { newNote, openInNotepad } from './nota'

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
let waiting: Timer | undefined
// The box as it was before the last command, for "undo".
let previous: string | undefined

// The open microphone of this session (only where the person switched it on).
type Note = Session & { path: string }
let ear: { mark: string; isRecording: boolean; previous: string; status: string; note?: Note; isAuto?: boolean } | undefined

type Ear = Keys & { silencioNoClaude: number; anotar: string; pastaNotas: string }

async function settings($: EngineInterface): Promise<Ear> {
  const own = JSON.parse(await $.fs.read(`${$.plugin.root}/ouvido/ouvido.json`))
  try {
    const path = `${await $.env.get('HOME')}/.config/regolith/configuracoes/ouvido.json`
    return { ...own, ...JSON.parse(await $.fs.read(path)) }
  } catch {
    return own
  }
}

async function startNote($: EngineInterface, folder: string) {
  const path = await newNote($, folder)
  if (!ear) return
  ear.note = { path, text: '', cursor: 0, previous: '', isRecording: true }
  ear.status = 'anotando'
}

// A phrase of the note: the file always holds what was said so far.
async function onNote($: EngineInterface, phrase: string, keys: Ear, list: Words) {
  const note = ear?.note
  if (!ear || !note || !phrase.trim()) return
  const next = hear(note, phrase, list, keys)
  const isDone = !next.isRecording
  const text = isDone ? next.send : organize(next.text, list, true)
  if (text !== undefined) await $.fs.write(note.path, `${text}\n`)
  ear.status = next.did
  if (!isDone) {
    ear.note = { path: note.path, text: next.text, cursor: next.cursor, previous: next.previous, isRecording: true }
    return
  }
  ear.note = undefined
  if (text === undefined) return
  await openInNotepad($, note.path)
  ear.status = 'nota aberta no Bloco de Notas'
}

// One phrase from the listener: the box is read first, so typing and speaking mix.
async function onPhrase($: EngineInterface, phrase: string) {
  if (!ear) return
  const keys = await settings($)
  const list = await words($)
  const rest = ear.note || ear.isRecording ? undefined : afterTrigger(phrase, keys.anotar)
  if (rest !== undefined) await startNote($, keys.pastaNotas)
  if (ear.note) {
    await onNote($, rest ?? phrase, keys, list)
    $.ui.invalidate('ui.render')
    return
  }
  const box = await $.prompt.read()
  const next = hear({ ...box, previous: ear.previous, isRecording: ear.isRecording }, phrase, list, keys)
  const wasRecording = ear.isRecording
  ear.isRecording = next.isRecording
  ear.previous = next.previous
  ear.status = next.did
  if (wasRecording || next.isRecording) {
    await $.prompt.fill({ text: next.text, cursor: next.cursor })
    await show($, next.text)
  }
  $.ui.invalidate('ui.render')
  if (next.send) void $.prompt.submit({ text: next.send, asUser: true })
}

async function closeEar($: EngineInterface) {
  const mark = ear?.mark
  ear = undefined
  $.ui.invalidate('ui.render')
  if (mark) await $.process.run(['pkill', '-f', mark])
}

async function openEar($: EngineInterface, isNote = false, isAuto = false) {
  const mine = { mark: `ouvido-${await $.session.id()}`, isRecording: false, previous: '', status: 'carregando o modelo...', isAuto }
  ear = mine
  $.ui.invalidate('ui.render')
  const runtime = (await $.env.get('XDG_RUNTIME_DIR')) ?? '/tmp'
  const { silencioNoClaude, pastaNotas } = await settings($)
  let error = ''
  try {
    if (isNote) await startNote($, pastaNotas)
    // The lock keeps a single tab listening: two would write what was said twice.
    const stream = $.process.spawn({
      argv: [
        'flock', '--no-fork', '--nonblock', '--conflict-exit-code', '75', `${runtime}/claude-ouvido.lock`,
        `${$.plugin.root}/ouvido/ouvido.sh`, '--marca', mine.mark, '--silencio', String(isAuto ? 31536000 : silencioNoClaude),
      ],
    })
    const pending = { stdout: '', stderr: '' }
    for await (const { stream: from, text } of stream) {
      const lines = (pending[from] + text).split('\n')
      pending[from] = lines.pop()!
      for (const line of lines) {
        if (ear !== mine) continue
        if (from === 'stdout') await onPhrase($, line)
        else if (line.startsWith('pode falar')) mine.status = 'pode falar'
        else if (line === '[ouvindo]') mine.status = 'ouvindo você...'
        else if (!line.startsWith('[')) error = line
        $.ui.invalidate('ui.render')
      }
    }
    const { code } = await stream.result
    // a broken microphone is reported once, not retried every few seconds
    if (ear === mine && code && code !== 75) isMuted = isAuto
    if (ear === mine && code && !(isAuto && code === 75)) $.ui.toast(code === 75 ? 'ouvido: outra aba já está ouvindo' : `ouvido parou: ${error}`)
  } catch (failure) {
    if (ear === mine) $.ui.toast(`ouvido: ${String(failure)}`)
  }
  if (ear === mine) {
    ear = undefined
    $.ui.invalidate('ui.render')
  }
}

// "Always listening" is switched in the regolith settings; this follows it. A single
// tab gets the microphone, and /ouvir mutes this one until it is asked again.
let isMuted = false

async function follow($: EngineInterface) {
  const home = await $.env.get('HOME')
  const isWanted =
    (await $.fs.exists(`${home}/.config/regolith/ouvido.on`)) && (await $.fs.exists(`${home}/.config/regolith/ouvido.sempre`))
  if (!isWanted) {
    isMuted = false
    if (ear?.isAuto) await closeEar($)
    return
  }
  if (ear || isMuted) return
  const lock = `${(await $.env.get('XDG_RUNTIME_DIR')) ?? '/tmp'}/claude-ouvido.lock`
  if ((await $.process.run(['flock', '--nonblock', lock, 'true'])).exitCode === 0) void openEar($, false, true)
}

// The mark is made by scripts/ouvido-setup.sh --pc-pessoal and never synced.
async function noMicrophone($: EngineInterface): Promise<string | undefined> {
  if (await $.fs.exists(`${await $.env.get('HOME')}/.config/regolith/ouvido.on`)) return
  return 'Aqui o microfone na placa não está ligado (é só do PC pessoal). Use o /voice.'
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    await $.command.register({ name: 'record-on-note', description: 'Anota o que você falar num arquivo e abre no Bloco de Notas', immediate: true })
    await $.command.register({ name: 'ouvir', description: 'Liga ou desliga o microfone na placa de vídeo (record / finish)', immediate: true })
    // never in a headless run: a script must not open the microphone
    if (e.isInteractive) {
      $.clock.after(1500, () => void follow($))
      $.clock.every(10000, () => void follow($))
    }
    return next(e)
  })

  on('command.run', { command: 'record-on-note' }, async $ => {
    const missing = await noMicrophone($)
    if (missing) return { text: missing }
    const { enviar, pastaNotas } = await settings($)
    if (ear) await startNote($, pastaNotas)
    else void openEar($, true)
    $.ui.invalidate('ui.render')
    return { text: `Anotando: fale, e diga "${enviar}" para abrir no Bloco de Notas. Nada vai para o Claude.` }
  })

  on('command.run', { command: 'ouvir' }, async $ => {
    if (ear) {
      isMuted = true
      await closeEar($)
      return { text: 'Microfone desligado.' }
    }
    const missing = await noMicrophone($)
    if (missing) return { text: missing }
    const keys = await settings($)
    isMuted = false
    void openEar($)
    return { text: `Microfone ligado: diga "${keys.gravar}" para ditar e "${keys.enviar}" para enviar. /ouvir desliga.` }
  })


  on('prompt.change', async ($, e, next) => {
    const result = await next(e)
    await show($, e.text)
    // Dictation is the 'engine' kind; typed or recalled text never moves the cursor.
    waiting?.cancel()
    const known = e.origin.kind === 'engine' ? await words($) : undefined
    if (known && apply(e.text, known, undefined, e.cursor)) {
      waiting = $.clock.after((known.espera ?? 5) * 1000, () => {
        void (async () => {
          const list = await words($)
          const { text: draft, cursor } = await $.prompt.read()
          const edit = apply(draft, list, previous, cursor)
          if (!edit) return
          previous = commands(draft.slice(0, cursor), list).text + draft.slice(cursor)
          await $.prompt.fill(edit)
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
    if ((preview === undefined && !ear) || e.props.hasSurvey) return next(e)
    const { Box, Text } = $.ui.resolve(e)
    return (
      <Box flexDirection="column">
        {await next(e)}
        {preview === undefined ? null : <Text dimColor>vai ser enviado assim:</Text>}
        {preview === undefined ? null : <Text color="success">{preview}</Text>}
        {ear?.note ? <Text dimColor>nota (diga finish para abrir):</Text> : null}
        {ear?.note ? <Text color="success">{organize(ear.note.text, await words($), true) || ' '}</Text> : null}
        {ear ? (
          <Text color={ear.isRecording ? 'error' : 'subtle'} bold={ear.isRecording}>
            {ear.note ? '● ANOTANDO' : ear.isRecording ? '● GRAVANDO' : '○ microfone aberto'} · {ear.status}
          </Text>
        ) : null}
      </Box>
    )
  })
}
