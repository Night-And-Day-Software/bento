const vscode = require('vscode')
const fs = require('node:fs')
const path = require('node:path')
const { LanguageClient, TransportKind } = require('vscode-languageclient/node')

let client
let pending = Promise.resolve()

function serverPath(context) {
  const configured = vscode.workspace.getConfiguration('bento').get('serverPath', '').trim()
  if (configured) {
    if (!path.isAbsolute(configured)) throw new Error('bento.serverPath must be an absolute path.')
    return configured
  }
  const file = process.platform === 'win32' ? 'bento-lsp.exe' : 'bento-lsp'
  const bundled = context.asAbsolutePath(path.join('bin', file))
  return fs.existsSync(bundled) ? bundled : file
}

async function stop() {
  const previous = client
  client = undefined
  if (previous) await previous.dispose()
}

function activate(context) {
  const output = vscode.window.createOutputChannel('Bento')
  function restart() {
    pending = pending.then(async () => {
      await stop()
      const command = serverPath(context)
      client = new LanguageClient('bento', 'Bento', { command, transport: TransportKind.stdio }, {
        documentSelector: ['file', 'untitled'].map(scheme => ({ scheme, language: 'bento' })),
        outputChannel: output
      })
      await client.start()
    }).catch(error => {
      output.appendLine(String(error))
      vscode.window.showErrorMessage('Bento language server failed to start. Check bento.serverPath and the Bento output channel.', 'Settings')
        .then(choice => { if (choice) vscode.commands.executeCommand('workbench.action.openSettings', 'bento.serverPath') })
    })
    return pending
  }
  context.subscriptions.push(output,
    vscode.commands.registerCommand('bento.restartServer', restart),
    vscode.workspace.onDidChangeConfiguration(event => {
      if (event.affectsConfiguration('bento.serverPath')) restart()
    }))
  return restart()
}

async function deactivate() {
  await pending
  await stop()
}
module.exports = { activate, deactivate }
