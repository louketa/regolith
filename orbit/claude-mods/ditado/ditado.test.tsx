import { expect, mock, test } from 'claude-code/testing'

import { apply, hear, organize } from './hooks/engine'

const words = { topico: ['tópico'], subtopico: ['subtópico', 'item', 'letra'], quebra: ['breakline', 'break line'], inicio: ['home'], fim: ['end'],
  artigos: ['o', 'a', 'um'], apagarPalavra: ['delete word'], apagarLinha: ['delete line'], apagarTudo: ['delete all'], desfazer: ['undo'],
  aspas: ['entre aspas'], parenteses: ['entre parênteses'], colchetes: ['entre colchetes'], destaque: ['destacado'],
  interrogacao: ['ponto de interrogação'], exclamacao: ['ponto de exclamação'], espera: 0.7,
  virgula: ['vírgula'], esquerda: ['arrow left'], direita: ['arrow right'] }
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
  expect(apply('corrigir o login. Home.', words)).toEqual({ text: 'corrigir o login.', cursor: 0 })
  expect(apply('corrigir o login, end', words)).toEqual({ text: 'corrigir o login', cursor: 16 })
  expect(apply('Home', words)).toEqual({ text: '', cursor: 0 })
  expect(apply('abrir a home', words)).toBeUndefined()
  expect(apply('a home page', words)).toBeUndefined()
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

test('reserved words being talked about stay as text', async () => {
  expect(run('Nós já fizemos o breakline. Estamos testando')).toBe('Nós já fizemos o breakline. Estamos testando')
  expect(apply('já fizemos o home', words)).toBeUndefined()
  expect(run('Tópico um, login. Item a breakline celular')).toContain('\n')
})

test('delete word, line and all, and undo', async () => {
  expect(apply('corrigir o login hoje. Delete word.', words)?.text).toBe('corrigir o login')
  expect(apply('um dois três. Delete word. Delete word.', words)?.text).toBe('um')
  expect(apply('Primeira frase. Segunda frase. Delete line.', words)?.text).toBe('Primeira frase.')
  expect(apply('tópico um, login, tópico dois, deploy, delete line', words)?.text).toBe('tópico um, login')
  expect(apply('qualquer coisa. Delete all.', words)?.text).toBe('')
  expect(apply('um. Undo.', words, 'um dois')?.text).toBe('um dois')
})

test('two-word commands fire without punctuation, however they are written', async () => {
  expect(apply('um dois delete all', words)?.text).toBe('')
  expect(apply('Primeira. segunda frase delete line', words)?.text).toBe('Primeira.')
  expect(apply('um dois Delete, all.', words)?.text).toBe('')
  expect(apply('um dois deleteword', words)?.text).toBe('um')
  expect(apply('até o fim do front end', words)).toBeUndefined()
})

test('spoken symbols wrap and punctuate', async () => {
  expect(run('Só no meu computador. Entre aspas, WSL.')).toBe('Só no meu computador. "WSL".')
  expect(run('rodar entre parênteses no pessoal, e entre colchetes WSL')).toBe('rodar (no pessoal), e [WSL]')
  expect(run('usar destacado git push. Pegou ponto de interrogação')).toBe('usar `git push`. Pegou?')
  expect(run('o comando é o entre aspas ou entre parênteses')).toBe('o comando é o entre aspas ou entre parênteses')
})

test('comma, arrows, and commands in the middle of the box', async () => {
  expect(run('Último prompt aqui. Vírgula. Seguimos')).toBe('Último prompt aqui, Seguimos')
  expect(apply('abc. Arrow left. Arrow left.', words)).toEqual({ text: 'abc.', cursor: 2 })
  expect(apply('um dois delete word três', words, undefined, 'um dois delete word'.length)).toEqual({ text: 'um três', cursor: 2 })
})

test('record starts, a pause runs the command, finish sends', async () => {
  const keys = { gravar: 'record', enviar: 'finish' }
  let state = { text: '', cursor: 0, previous: '', isRecording: false }
  const say = (phrase: string) => {
    const next = hear(state, phrase, words, keys)
    state = next
    return next
  }
  expect(say('conversa solta').text).toBe('')
  expect(say('Record. Tópico um, corrigir o login hoje.').isRecording).toBe(true)
  expect(say('Delete word.').text).toBe('Tópico um, corrigir o login')
  expect(say('Finish.').send).toBe('1-> Corrigir o login.')
  expect(state.isRecording).toBe(false)
})

test('the open microphone writes the box and sends on finish', async ($, on) => {
  let box = { text: '', cursor: 0 }
  const sent: string[] = []
  let finished: () => void
  const done = new Promise<void>(resolve => (finished = resolve))
  const config = { ...words, gravar: 'record', enviar: 'finish', silencioNoClaude: 900 }
  on('env.get', () => ({ value: '/home/someone' }))
  on('fs.read', () => ({ value: JSON.stringify(config) }))
  on('fs.exists', () => ({ value: true }))
  on('session.id', () => ({ value: 'abc' }))
  on('prompt.read', () => ({ value: box }))
  on('prompt.fill', (_, e) => {
    box = { text: e.text, cursor: e.cursor ?? e.text.length }
    return { isFilled: true }
  })
  on('prompt.submit', (_, e) => {
    sent.push(e.text)
    finished()
    return { text: e.text }
  })
  on('process.spawn', async function* () {
    yield { stream: 'stdout' as const, text: 'Record. Tópico um, login.\nTópico dois, ' }
    yield { stream: 'stdout' as const, text: 'deploy. Finish.\n' }
    return { code: 0, signal: null }
  })
  on('ui.toast', () => ({ value: undefined }))

  await $.command.run({ command: 'ouvir', args: '' })
  await done
  expect(sent).toEqual(['1-> Login.\n2-> Deploy.'])
})

test('record on note writes a file, opens Notepad and sends nothing', async ($, on) => {
  const files: string[] = []
  const ran: string[][] = []
  let sent = 0
  let opened: () => void
  const done = new Promise<void>(resolve => (opened = resolve))
  const config = { ...words, gravar: 'record', enviar: 'finish', anotar: 'record on note', pastaNotas: '/notas', silencioNoClaude: 900 }
  on('env.get', () => ({ value: '/home/someone' }))
  on('fs.read', () => ({ value: JSON.stringify(config) }))
  on('fs.exists', () => ({ value: true }))
  on('fs.write', (_, e) => {
    files.push(e.text)
    return { value: undefined }
  })
  on('session.id', () => ({ value: 'abc' }))
  on('process.run', (_, e) => {
    ran.push([...e.argv])
    if (e.argv[0] === 'setsid') opened()
    return { value: { exitCode: 0, stdout: 'x', stderr: '' } }
  })
  on('prompt.submit', (_, e) => {
    sent++
    return { text: e.text }
  })
  on('process.spawn', async function* () {
    yield { stream: 'stdout' as const, text: 'Record on-note. Tópico um, leite.\nTópico dois, pão. Finish.\n' }
    return { code: 0, signal: null }
  })
  on('ui.toast', () => ({ value: undefined }))

  await $.command.run({ command: 'ouvir', args: '' })
  await done
  expect(files.at(-1)).toBe('1-> Leite.\n2-> Pão.\n')
  expect(ran.at(-1)?.at(-2)).toBe('/mnt/c/Windows/System32/notepad.exe')
  expect(sent).toBe(0)
})

// The spawn itself is checked in a real session: the kit does not stream one opened by a timer.
test('only an interactive session looks for the microphone switch', async ($, on) => {
  const clock = mock.clock(on)
  const ran: string[] = []
  on('command.register', () => ({ value: { command: 'x' } }))
  on('session.start', (_, e) => ({ cwd: e.cwd }))
  on('env.get', () => ({ value: '/home/someone' }))
  on('fs.exists', () => ({ value: true }))
  on('process.run', (_, e) => {
    ran.push(e.argv[0]!)
    return { value: { exitCode: 1, stdout: '', stderr: '' } }
  })

  await $.session.start({ cwd: '/', surface: 'terminal', isInteractive: false })
  await clock.advance(2000)
  expect(ran).toHaveLength(0)
  await $.session.start({ cwd: '/', surface: 'terminal', isInteractive: true })
  await clock.advance(2000)
  expect(ran).toEqual(['flock'])
})
