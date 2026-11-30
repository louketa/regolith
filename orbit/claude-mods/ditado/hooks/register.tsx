import type { EngineInterface, Register, Timer } from 'claude-code'

import { apply, commands, help, organize } from './engine'
import type { Words } from './engine'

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
// What dictation last wrote, to see how it spelled a word that did not fire.
let heard: string | undefined

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    await $.command.register({ name: 'atalhos', description: 'Lista as palavras reservadas do ditado', immediate: true })
    return next(e)
  })

  on('command.run', { command: 'atalhos' }, async $ => ({ text: help(await words($), heard) }))

  on('prompt.change', async ($, e, next) => {
    const result = await next(e)
    await show($, e.text)
    // Dictation is the 'engine' kind; typed or recalled text never moves the cursor.
    waiting?.cancel()
    if (e.origin.kind === 'engine' && e.text.trim()) heard = e.text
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
