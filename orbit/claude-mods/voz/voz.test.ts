import { expect, test } from 'claude-code/testing'

import { speakable } from './hooks/register'

test('only what can be said is left', async () => {
  const reply = '1-> **Pronto** 🤝 veja [o PR](https://example.com/1)\n```ts\nconst a = 1\n```\n| a |\n|---|\n- 2.A-> `deploy` ok KKKK'
  expect(speakable(reply)).toBe('Pronto veja o PR deploy ok')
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
