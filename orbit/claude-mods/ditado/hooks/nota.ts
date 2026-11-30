// The note mode: what is said goes to a text file, opened in Notepad on "finish". Nothing goes to Claude.
import type { EngineInterface } from 'claude-code'

const WINDOWS = '/mnt/c/Windows/System32'

// A new file in the chosen folder, or in "Notas de voz" inside the Windows Documents.
export async function newNote($: EngineInterface, folder: string): Promise<string> {
  let dir = folder.replace(/^~(?=\/)/, (await $.env.get('HOME')) ?? '~')
  if (!dir) {
    const shell = `${WINDOWS}/WindowsPowerShell/v1.0/powershell.exe`
    const found = await $.process.run([shell, '-NoProfile', '-Command', "[Environment]::GetFolderPath('MyDocuments')"])
    const unix = await $.process.run(['wslpath', '-u', found.stdout.trim()])
    if (found.exitCode !== 0 || unix.exitCode !== 0) throw new Error('não achei a pasta Documentos do Windows')
    dir = `${unix.stdout.trim()}/Notas de voz`
  }
  await $.process.run(['mkdir', '-p', dir])
  const stamp = (await $.process.run(['date', '+%Y-%m-%d-%H%M%S'])).stdout.trim()
  return `${dir}/nota-${stamp}.txt`
}

export async function openInNotepad($: EngineInterface, path: string) {
  const windows = (await $.process.run(['wslpath', '-w', path])).stdout.trim()
  // detached: Notepad stays open and nothing here waits for it
  await $.process.run(['setsid', '-f', 'sh', '-c', 'exec "$0" "$1" >/dev/null 2>&1', `${WINDOWS}/notepad.exe`, windows])
}
