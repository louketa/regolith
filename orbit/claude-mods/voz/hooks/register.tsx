import type { EngineInterface, Register, Timer } from 'claude-code'

type Config = { voz: string; ritmo: number; modelo: string; lerDireto: number; instrucao: string }

// What is left of a markdown reply once everything that cannot be said is gone.
export function speakable(markdown: string): string {
  return markdown
    .replace(/(```|~~~)[\s\S]*?(\1|$)/g, ' ')
    .replace(/^\s*\|.*$/gm, ' ')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/https?:\/\/\S+/g, ' ')
    .replace(/^\s*(?:#{1,6}|[-*+>])\s+/gm, '')
    .replace(/\d+(?:\.[A-Za-z\d]+)*\s?(?:->|→)\s*/g, '')
    .replace(/[`*]/g, '')
    .replace(/\p{Extended_Pictographic}|️/gu, '')
    .replace(/k{3,}/gi, '')
    .replace(/\s+/g, ' ')
    .trim()
}

// Each new utterance, or a stop, takes a new turn number: older work gives up.
let latest = 0
// The wav of this session's speech, queued or playing: its name finds the process.
let playing: string | undefined
// Set only while sound is coming out; the indicator is drawn from it.
let frame: number | undefined
let ticker: Timer | undefined

const LEVELS = '▁▂▃▄▅▆▇█'

// Decorative bars: they move while the voice plays, not with its volume.
export function wave(step: number, width = 12): string {
  return Array.from({ length: width }, (_, i) => {
    const height = Math.abs(Math.sin(step * 0.7 + i * 1.3) * Math.cos(step * 0.3 + i * 0.5))
    return LEVELS[Math.round(height * (LEVELS.length - 1))]
  }).join('')
}

function hide($: EngineInterface) {
  ticker?.cancel()
  ticker = undefined
  frame = undefined
  $.ui.invalidate('ui.render')
}

async function stop($: EngineInterface) {
  latest++
  const wav = playing
  playing = undefined
  hide($)
  if (wav) await $.process.run(['pkill', '-f', wav])
}

async function config($: EngineInterface): Promise<Config> {
  const own = JSON.parse(await $.fs.read(`${$.plugin.root}/voz.json`)) as Config
  try {
    const path = `${await $.env.get('HOME')}/.config/regolith/configuracoes/voz.json`
    return { ...own, ...(JSON.parse(await $.fs.read(path)) as Partial<Config>) }
  } catch {
    return own
  }
}

async function summary($: EngineInterface, answer: string, cfg: Config): Promise<string> {
  const plain = speakable(answer)
  if (plain.length <= cfg.lerDireto) return plain
  const reply = await $.model.complete({
    model: cfg.modelo,
    system: cfg.instrucao,
    prompt: answer.slice(0, 8000),
    maxTokens: 300,
    timeoutMs: 20000,
  })
  return reply.isAnswered ? speakable(reply.text) : plain.slice(0, cfg.lerDireto)
}

async function say($: EngineInterface, answer: string) {
  await stop($)
  const mine = latest
  try {
    const cfg = await config($)
    const text = await summary($, answer, cfg)
    if (!text || mine !== latest) return

    const data = (await $.env.get('XDG_DATA_HOME')) ?? `${await $.env.get('HOME')}/.local/share`
    const runtime = (await $.env.get('XDG_RUNTIME_DIR')) ?? '/tmp'
    const wav = `${runtime}/claude-voz-${await $.session.id()}-${mine}.wav`
    // The audio never outlives the speech, even when it is cut off or fails.
    try {
      const made = await $.process.run(
        [
          `${data}/piper/venv/bin/piper`,
          '-m', `${data}/piper/voices/${cfg.voz}.onnx`,
          '--length-scale', String(cfg.ritmo),
          '-f', wav,
        ],
        { stdin: text, timeoutMs: 60000 },
      )
      if (made.exitCode !== 0) throw new Error(made.stderr.trim().split('\n').pop())

      if (mine === latest) {
        playing = wav
        // One voice at a time across every session: the lock queues them. The
        // empty line says this one got its turn, and exec keeps the same process.
        const lock = `${runtime}/claude-voz.lock`
        const stream = $.process.spawn({
          argv: ['flock', '--no-fork', lock, 'sh', '-c', 'echo; exec paplay --latency-msec=100 "$1"', 'sh', wav],
        })
        for await (const _ of stream) {
          if (mine !== latest || frame !== undefined) continue
          frame = 0
          ticker = $.clock.every(150, () => {
            if (frame !== undefined) frame++
            $.ui.invalidate('ui.render')
          })
          $.ui.invalidate('ui.render')
        }
        if (mine === latest) hide($)
      }
    } finally {
      await $.process.run(['rm', '-f', wav])
    }
  } catch (error) {
    if (mine !== latest) return
    hide($)
    $.ui.toast(`voz: ${String(error)} (rode scripts/piper-setup.sh)`)
  }
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    await $.command.register({ name: 'falar', description: 'Liga ou desliga a voz que resume as respostas', immediate: true })
    await $.command.register({ name: 'quieto', description: 'Corta a fala agora', immediate: true })
    return next(e)
  })

  on('command.run', { command: 'falar' }, async $ => {
    const isOn = !(await $.store.get('ligado'))
    await $.store.set('ligado', isOn)
    if (isOn) void say($, 'Voz ligada. Pode mandar.')
    else await stop($)
    return { text: isOn ? 'Voz ligada. /quieto corta a fala.' : 'Voz desligada.' }
  })

  on('command.run', { command: 'quieto' }, async $ => {
    await stop($)
    return { text: 'Quieto.' }
  })

  on('prompt.submit', async ($, e, next) => {
    await stop($)
    return next(e)
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    if (frame === undefined || e.props.hasSurvey) return next(e)
    const { Box, Text } = $.ui.resolve(e)
    return (
      <Box flexDirection="column">
        {await next(e)}
        <Box>
          <Text color="success" bold>
            🔊 falando {wave(frame)}
          </Text>
          <Text dimColor>  /quieto corta</Text>
        </Box>
      </Box>
    )
  })

  on('turn.complete', async ($, e, next) => {
    const result = await next(e)
    // Subagents stay silent, and so does a turn the person cut off.
    if (!e.agentId && e.reason === 'answer' && (await $.store.get('ligado'))) void say($, e.answer)
    return result
  })
}
