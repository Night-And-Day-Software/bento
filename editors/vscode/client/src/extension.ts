import * as vscode from 'vscode'
import * as path from 'node:path'
import { LanguageClient, ServerOptions, TransportKind } from 'vscode-languageclient/node'

let client: LanguageClient | undefined
let pending = Promise.resolve()

function serverOptions(context: vscode.ExtensionContext): ServerOptions {
  const configured = vscode.workspace.getConfiguration('parcel').get('serverPath', '').trim()
  if (configured) {
    if (!path.isAbsolute(configured)) throw new Error('parcel.serverPath must be an absolute path.')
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
  const output = vscode.window.createOutputChannel('Parcel')
  function restart() {
    pending = pending.then(async () => {
      await stop()
      client = new LanguageClient('parcel', 'Parcel', serverOptions(context), {
        documentSelector: ['file', 'untitled'].map(scheme => ({ scheme, language: 'parcel' })),
        outputChannel: output
      })
      await client.start()
    }).catch(error => {
      output.appendLine(String(error))
      vscode.window.showErrorMessage('Parcel language server failed to start. Check parcel.serverPath and the Parcel output channel.', 'Settings')
        .then(choice => { if (choice) vscode.commands.executeCommand('workbench.action.openSettings', 'parcel.serverPath') })
    })
    return pending
  }
  context.subscriptions.push(output,
    vscode.commands.registerCommand('parcel.restartServer', restart),
    vscode.workspace.onDidChangeConfiguration(event => {
      if (event.affectsConfiguration('parcel.serverPath')) restart()
    }))
  return restart()
}

export async function deactivate() {
  await pending
  await stop()
}
