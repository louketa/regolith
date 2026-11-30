import { expect, mock, test } from 'claude-code/testing'

import { jump, organize } from './hooks/register'

const words = { topico: ['tópico'], subtopico: ['subtópico', 'item', 'letra'], quebra: ['breakline', 'break line'], inicio: ['home'], fim: ['end'] }
const run = (text: string) => organize(text, words)

test('a dictated list becomes numbered topics', async () => {
  const said = 'Tópico um, corrigir o login, subtópico a, testar no celular, subtópico bê, rodar o lint, tópico dois, fazer o deploy.'
  expect(run(said)).toBe('1-> Corrigir o login:\n  1.A-> Testar no celular.\n  1.B-> Rodar o lint.\n2-> Fazer o deploy.')
})

test('the way the dictation actually punctuates', async () => {
  expect(run('Tópico 1. Testando português.')).toBe('1-> Testando português.')
  expect(run('Tópico 1. Login. Item A. Celular.')).toBe('1-> Login:\n  1.A-> Celular.')
})

test('next topic and next item count by themselves', async () => {
  expect(run('1-> Login\nNovo item, celular. Próximo tópico, deploy')).toBe(
    '1-> Login:\n  1.A-> Celular.\n2-> Deploy',
  )
})

test('the last line gets its period only when sent', async () => {
  expect(organize('Tópico um, login. Letra a, celular', words)).toBe('1-> Login:\n  1.A-> Celular')
  expect(organize('1-> Login:\n  1.A-> Celular', words, true)).toBe('1-> Login:\n  1.A-> Celular.')
})

test('a spoken break starts a new line under the item text', async () => {
  const said = 'Tópico um, login. Breakline. usar o token. Subtópico a, testar break line no celular. Tópico dois, deploy'
  const out = organize(said, words, true)
  expect(out).toBe('1-> Login.\n    Usar o token:\n  1.A-> Testar\n        No celular.\n2-> Deploy.')
  expect(organize(out, words, true)).toBe(out)
  expect(run("quando eu disser 'breakline' quebra")).toBe("quando eu disser 'breakline' quebra")
})

test('organizing twice changes nothing, and talk about topics is left alone', async () => {
  const once = run('Tópico um, login')
  expect(run(once)).toBe(once)
  expect(run('esse é o tópico um do documento')).toBe('esse é o tópico um do documento')
  expect(run('Tópico importante: o login')).toBe('Tópico importante: o login')
})

test('dictation shows a preview and leaves the box alone', async ($, on) => {
  let writes = 0
  on('env.get', () => ({ value: '/home/someone' }))
  on('fs.read', () => ({ value: JSON.stringify(words) }))
  on('prompt.fill', () => {
    writes++
    return { isFilled: true }
  })
  on('prompt.change', (_, e) => ({ text: e.text }))
  on('ui.render', ($, e) => {
    const { Text } = $.ui.resolve(e)
    return <Text>nada</Text>
  })

  await $.prompt.change({ text: 'Tópico um, login', cursor: 16, origin: { kind: 'engine' } })
  const band = await $.ui.mount({ plugin: 'ditado', surface: 'terminal', component: 'AbovePrompt', props: { hasSurvey: false, isCollapsed: false } })
  expect(await band.find({ type: 'Text', text: /1-> Login\./ })).toBeTruthy()
  expect(writes).toBe(0)
  await band.unmount()
})

test('home and end are commands only when said on their own', async () => {
  expect(jump('corrigir o login. Home.', words)).toEqual({ text: 'corrigir o login.', cursor: 0 })
  expect(jump('corrigir o login, end', words)).toEqual({ text: 'corrigir o login', cursor: 16 })
  expect(jump('Home', words)).toEqual({ text: '', cursor: 0 })
  expect(jump('abrir a home', words)).toBeUndefined()
  expect(jump('a home page', words)).toBeUndefined()
})

test('a dictated home moves the cursor after the box settles', async ($, on) => {
  const clock = mock.clock(on)
  const filled: unknown[] = []
  on('env.get', () => ({ value: '/home/someone' }))
  on('fs.read', () => ({ value: JSON.stringify(words) }))
  on('prompt.read', () => ({ value: { text: 'login. Home.', cursor: 12 } }))
  on('prompt.fill', (_, e) => {
    filled.push({ text: e.text, cursor: e.cursor })
    return { isFilled: true }
  })
  on('prompt.change', (_, e) => ({ text: e.text }))

  await $.prompt.change({ text: 'login. Home.', cursor: 12, origin: { kind: 'engine' } })
  expect(filled).toEqual([])
  await clock.advance(800)
  expect(filled).toEqual([{ text: 'login.', cursor: 0 }])
})
