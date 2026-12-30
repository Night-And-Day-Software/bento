import * as vscode from 'vscode'
import * as path from 'node:path'
import { LanguageClient, ServerOptions, TransportKind } from 'vscode-languageclient/node'

let client: LanguageClient | undefined
let pending = Promise.resolve()

function serverOptions(context: vscode.ExtensionContext): ServerOptions {
  const configured = vscode.workspace.getConfiguration('keldro').get('serverPath', '').trim()
  if (configured) {
    if (!path.isAbsolute(configured)) throw new Error('keldro.serverPath must be an absolute path.')
    return { command: configured, transport: TransportKind.stdio }
  }
  return { module: context.asAbsolutePath('dist/server.js'), transport: TransportKind.ipc }
}

async function stop() {
  const previous = client
  client = undefined
  if (previous) await previous.dispose()
}

export function activate(context: vscode.ExtensionContext) {
  const output = vscode.window.createOutputChannel('Keldro')
  function restart() {
    pending = pending.then(async () => {
      await stop()
      client = new LanguageClient('keldro', 'Keldro', serverOptions(context), {
        documentSelector: ['file', 'untitled'].map(scheme => ({ scheme, language: 'keldro' })),
        outputChannel: output
      })
      await client.start()
    }).catch(error => {
      output.appendLine(String(error))
      vscode.window.showErrorMessage('Keldro language server failed to start. Check keldro.serverPath and the Keldro output channel.', 'Settings')
        .then(choice => { if (choice) vscode.commands.executeCommand('workbench.action.openSettings', 'keldro.serverPath') })
    })
    return pending
  }
  context.subscriptions.push(output,
    vscode.commands.registerCommand('keldro.restartServer', restart),
    vscode.workspace.onDidChangeConfiguration(event => {
      if (event.affectsConfiguration('keldro.serverPath')) restart()
    }))
  return restart()
}

export async function deactivate() {
  await pending
  await stop()
}
