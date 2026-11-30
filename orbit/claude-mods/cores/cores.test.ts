import { expect, test } from 'claude-code/testing'

import { blocks, compile } from './hooks/register'

const { inline, decorate } = compile({ tech: ['Vue', 'Vuex', 'eslint'], jargao: ['deploy', 'pull', 'pull request'] })

const kinds = (text: string) =>
  inline(text)
    .filter(r => r.kind)
    .map(r => `${r.kind}:${r.text}`)

test('paints PR, tech names, topics and numbers', async () => {
  expect(kinds('1-> abri o PR #546 no Vuex')).toEqual(['topic:1->', 'pr:PR #546', 'tech:Vuex'])
  expect(kinds('**2.A->** 3.021 testes passam')).toEqual(['topic:2.A->', 'number:3.021', 'good:passam'])
})

test('a negated error is good news', async () => {
  expect(kinds('o eslint não deu erro')).toEqual(['tech:eslint', 'good:não deu erro'])
  expect(kinds('o build falhou')).toEqual(['bad:falhou'])
})

test('plain words stay plain, identifiers do not', async () => {
  expect(kinds('Terminei as correções')).toEqual([])
  expect(kinds('clientId em session.store.ts')).toEqual(['file:clientId', 'file:session.store.ts'])
})

test('fences and tables are left to the markdown element', async () => {
  const out = blocks('oi\n```ts\nconst a = 1\n```\n| a |\n|---|\n- item')
  expect(out.map(b => b.type)).toEqual(['line', 'raw', 'raw', 'item'])
})

test('jargon ignores case, takes a plural and prefers the longer term', async () => {
  expect(kinds('Deploys e pull requests')).toEqual(['jargon:Deploys', 'jargon:pull requests'])
  expect(kinds('redeployado')).toEqual([])
})

test('the reply is drawn with colors', async ($, on) => {
  on('env.get', () => ({ value: '/home/someone' }))
  on('fs.read', () => ({ value: '{ "tech": ["Vuex"] }' }))
  const ui = await $.ui.mount({
    plugin: 'cores',
    surface: 'terminal',
    component: 'AssistantMessage',
    props: { text: 'abri o PR #546', isFirstOfReply: true },
  })
  expect((await ui.find({ type: 'Text', text: /^PR #546$/ }))?.text).toBe('PR #546')
  await ui.unmount()
})

test('the draft is painted at the right offsets', async () => {
  const draft = 'abri o PR #546 no Vuex'
  expect(decorate(draft).map(d => draft.slice(d.start, d.end))).toEqual(['PR #546', 'Vuex'])
})
