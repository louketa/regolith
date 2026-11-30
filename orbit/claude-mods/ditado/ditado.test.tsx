import { expect, mock, test } from 'claude-code/testing'

import { apply, help, organize } from './hooks/engine'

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

test('the help lists every reserved word and what was heard', async () => {
  const text = help(words, 'delet ol')
  expect(text).toContain('delete all')
  expect(text).toContain('«delet ol»')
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
