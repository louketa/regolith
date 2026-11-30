import { expect, mock, test } from 'claude-code/testing'

import { speakable, wave } from './hooks/register'

test('only what can be said is left', async () => {
  const reply = '1-> **Pronto** 🤝 veja [o PR](https://example.com/1)\n```ts\nconst a = 1\n```\n| a |\n|---|\n- 2.A-> `deploy` ok KKKK'
  expect(speakable(reply)).toBe('Pronto veja o PR deploy ok')
})

test('the bars keep their width and move', async () => {
  expect(wave(1)).toHaveLength(12)
  expect(wave(1) === wave(2)).toBe(false)
})

test('a short reply goes to piper as it is, once the voice is on', async ($, on) => {
  const config = { voz: 'v', ritmo: 1, modelo: 'haiku', lerDireto: 220, instrucao: '' }
  let heard: (text: string) => void
  const said = new Promise<string>(resolve => (heard = resolve))

  on('store.get', () => ({ value: true }))
  on('env.get', () => ({ value: '/home/someone' }))
  on('fs.read', () => ({ value: JSON.stringify(config) }))
  on('session.id', () => ({ value: 'abc' }))
  on('process.run', (_, e) => {
    if (e.argv[0]!.endsWith('piper')) heard(e.init?.stdin as string)
    return { value: { exitCode: 1, stdout: '', stderr: 'stop here' } }
  })
  on('ui.toast', () => ({ value: undefined }))
  on('turn.complete', (_, e) => ({ text: e.answer }))

  await $.turn.complete({ answer: '**Subi** tudo.', durationMs: 1, isAborted: false, turnId: 't1', reason: 'answer' })
  expect(await said).toBe('Subi tudo.')
})

test('the indicator shows only while sound comes out', async ($, on) => {
  const config = { voz: 'v', ritmo: 1, modelo: 'haiku', lerDireto: 220, instrucao: '' }
  let started: () => void
  let finish: () => void
  const sounding = new Promise<void>(resolve => (started = resolve))
  const done = new Promise<void>(resolve => (finish = resolve))

  on('store.get', () => ({ value: true }))
  on('env.get', () => ({ value: '/home/someone' }))
  on('fs.read', () => ({ value: JSON.stringify(config) }))
  on('session.id', () => ({ value: 'abc' }))
  on('process.run', () => ({ value: { exitCode: 0, stdout: '', stderr: '' } }))
  on('process.spawn', async function* () {
    yield { stream: 'stdout' as const, text: '\n' }
    started()
    await done
    return { code: 0, signal: null }
  })
  mock.clock(on)
  on('ui.toast', () => ({ value: undefined }))
  on('turn.complete', (_, e) => ({ text: e.answer }))
  on('ui.render', ($, e) => {
    const { Text } = $.ui.resolve(e)
    return <Text>nada</Text>
  })

  const band = { plugin: 'voz', surface: 'terminal', component: 'AbovePrompt', props: { hasSurvey: false, isCollapsed: false } } as const
  const quiet = await $.ui.mount(band)
  expect(await quiet.find({ type: 'Text', text: /falando/ })).toBeFalsy()
  await quiet.unmount()

  await $.turn.complete({ answer: 'Pronto.', durationMs: 1, isAborted: false, turnId: 't2', reason: 'answer' })
  await sounding
  const speaking = await $.ui.mount(band)
  expect(await speaking.find({ type: 'Text', text: /falando/ })).toBeTruthy()
  await speaking.unmount()
  finish!()
})
