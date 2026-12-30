import { Diagnostic, DiagnosticSeverity, Range, SymbolKind as Kind } from 'vscode-languageserver/node'
import { TextDocument } from 'vscode-languageserver-textdocument'

const kinds: Record<string, Kind> = {
  struct: Kind.Struct, type: Kind.Struct, enum: Kind.Enum, class: Kind.Class,
  trait: Kind.Interface, impl: Kind.Namespace, const: Kind.Constant, var: Kind.Variable
}
export interface Entry {
  name: string
  kind: Kind
  signature: string
  docs: string
  start: number
  end: number
  owner?: Entry
  params?: string[]
}

// Split only at top-level commas, including for tuple and generic parameters.
function parameters(text: string) {
  let depth = 0, start = 0
  const parts: string[] = []
  for (let i = 0; i < text.length; i++) {
    if ('(<[{'.includes(text[i])) depth++
    if (')>]}'.includes(text[i])) depth--
    if (!depth && text[i] === ',') {
      parts.push(text.slice(start, i).trim())
      start = i + 1
    }
  }
  if (text.slice(start).trim()) parts.push(text.slice(start).trim())
  return parts
}

export function analyze(doc: TextDocument) {
  const text = doc.getText()
  const range = (start: number, end: number) => Range.create(doc.positionAt(start), doc.positionAt(end))
  const diagnostics: Diagnostic[] = []
  function error(i: number, message: string) {
    diagnostics.push(Diagnostic.create(range(i, i + 1), message, DiagnosticSeverity.Error, undefined, 'Keldro'))
  }

  // Mask literals and comments in UTF-16 units so offsets still match VS Code.
  const chars = text.split('')
  const stack: { at: number, close: string, resumeString: boolean }[] = []
  const pairs = new Map<number, number>()
  let quote = ''
  for (let i = 0; i < text.length; i++) {
    const c = text[i]
    if (quote && c === '\n') {
      error(i - 1, 'Unclosed literal')
      quote = ''
    }
    const interpolation = quote === '"' && c === '{' && text[i + 1] !== '{'
    if (quote && !interpolation) {
      chars[i] = ' '
      if (c === quote) quote = ''
      else if (c === '\\' || ('{}'.includes(c) && text[i + 1] === c)) {
        if (i + 1 < text.length) chars[++i] = ' '
      }
      continue
    }
    if (c === '"' || c === "'") {
      quote = c
      chars[i] = ' '
    } else if (text.startsWith('--', i)) {
      const block = text[i + 2] === '['
      const end = text.indexOf(block ? ']--' : '\n', i + 2)
      if (block && end < 0) error(i, 'Unclosed --[ block comment')
      const stop = end < 0 ? text.length : end + (block ? 3 : 0)
      for (; i < stop; i++) if (text[i] !== '\n') chars[i] = ' '
      i--
    } else if ('({['.includes(c)) {
      stack.push({ at: i, close: ')}]'['({['.indexOf(c)], resumeString: interpolation })
      quote = ''
    } else if (')}]'.includes(c)) {
      const open = stack.at(-1)
      if (open?.close !== c) error(i, 'Unexpected ' + c)
      else {
        stack.pop()
        pairs.set(open.at, i)
        if (open.resumeString) quote = '"'
      }
    }
  }
  if (quote) error(text.length - 1, 'Unclosed literal')
  for (const open of stack) error(open.at, 'Expected ' + open.close)
  const code = chars.join('')
  for (const m of code.matchAll(/\b(?:const|var|struct|enum|trait|declare)\b[ \t]*(?=[=({;]|$)/gm)) {
    error(m.index!, 'Expected a name after ' + m[0].trim())
  }

  const entries: Entry[] = []
  const scopes: Entry[] = []
  const declaration = /\b(?:(?:declare\s+)?(?:pub\s+)?(struct|class|type|enum|trait|impl|const|var)\b\s*(?:<[^{}]*?>\s*)?([A-Za-z_]\w*)|declare\s+(?:pub\s+)?([A-Za-z_]\w*)\s*(?:<[^{}()]*>)?\s*\()/dg
  for (const m of code.matchAll(declaration)) {
    const start = m.index!
    const tag = m[1]
    const binding = tag === 'const' || tag === 'var'
    const name = m[2] || m[3]
    const offset = m.indices![tag ? 2 : 3][0]
    while (scopes.length && scopes.at(-1)!.end <= start) scopes.pop()
    const owner = scopes.at(-1)
    let params: string[] | undefined
    let cursor = start + m[0].length
    if (!tag) {
      const close = pairs.get(cursor - 1)
      if (close === undefined) continue
      params = parameters(text.slice(cursor, close))
      if (params.length && /^(?:ref\s+(?:mut\s+)?)?self\b/.test(params[0])) params.shift()
      cursor = close + 1
    }
    const tail = code.slice(cursor).match(/^[^;{}\n]*/)![0]
    const headerEnd = cursor + tail.length
    const body = !binding && code[headerEnd] === '{'
    const signature = text.slice(start, headerEnd).trim()
    const docs = []
    for (let line = doc.positionAt(start).line - 1; line >= 0; line--) {
      const comment = doc.getText(Range.create(line, 0, line + 1, 0)).trim()
      if (!comment.startsWith('---')) break
      docs.unshift(comment.slice(3).trim())
    }
    const entry: Entry = {
      name, start: offset, end: body ? pairs.get(headerEnd) ?? text.length : headerEnd,
      signature, docs: docs.join('\n'), owner, params,
      kind: tag ? kinds[tag] : owner ? Kind.Method : Kind.Function
    }
    entries.push(entry)
    if (body) scopes.push(entry)
    let from = offset
    for (const param of params ?? []) {
      const id = param.match(/^(\w+)\s*:/)?.[1]
      if (!id) continue
      const pos = text.indexOf(param, from)
      from = pos + param.length
      entries.push({ name: id, start: pos, end: from, owner: entry, kind: Kind.Variable, signature: param, docs: '' })
    }
  }
  return { doc, text, code, entries, diagnostics, range }
}
