export const keywords: Record<string, string> = {
  declare: 'Introduce a function, type or test.', pub: 'Export a declaration.',
  const: 'Bind an immutable value.', var: 'Bind a mutable value.',
  type: 'Declare a value type.', class: 'Declare a class with private fields.',
  enum: 'Declare a set of variants.', trait: 'Specify required methods.',
  impl: 'Implement methods for a type.', struct: 'Declare a record with named fields.',
  Self: 'The enclosing type.', self: 'The method receiver.',
  if: 'Branch on a boolean.', else: 'Handle the alternative branch.',
  match: 'Match a value against patterns.', case: 'Introduce a match arm.',
  for: 'Iterate over a range.', while: 'Repeat while a condition holds.',
  loop: 'Repeat until control leaves the block.', in: 'Introduce an iteration range.',
  break: 'Exit the loop.', continue: 'Skip to the next iteration.',
  return: 'Leave the function with an optional value.',
  proof: 'Check preconditions and postconditions.', incorrect: 'Handle a failed contract by returning or diverging.',
  result: 'Candidate return value in a postcondition.', move: 'Transfer ownership.',
  ref: 'Borrow a value.', mut: 'Make a borrow exclusive and writable.',
  true: 'Boolean true.', false: 'Boolean false.', none: 'Absent Option value.',
  as: 'Convert a value or rename an import.', unsafe: 'Introduce unchecked operations.',
  ptr_offset: 'Advance a raw pointer by a usize count of elements inside unsafe.',
  extern: 'Declare a foreign function.', test: 'Declare a test block.',
  '@bake': 'Import a module at compile time.'
}
export const types: Record<string, string> = {
  int: 'Alias for i64.', number: 'Alias for f64.', boolean: 'A truth value.',
  ptr: 'Raw pointer to a numeric scalar. Dereference in an unsafe block.',
  cstr: 'Read-only C byte pointer.', char: 'One Unicode scalar.', string: 'Owned UTF-8 text.', void: 'No return value.',
  never: 'A function that cannot return.', Option: 'Some(value) or None.',
  Result: 'Ok(value) or Err(error).', List: 'Growable buffer of elements.', Box: 'Owned heap value.'
}
for (const width of [8, 16, 32, 64, 128, 'size']) {
  const size = width === 'size' ? 'pointer-sized' : width + '-bit'
  types['i' + width] = 'Signed ' + size + ' integer.'
  types['u' + width] = 'Unsigned ' + size + ' integer.'
}
for (const width of [32, 64]) types['f' + width] = width + '-bit floating point.'

export const modules = ['compile', 'io', 'fmt', 'math', 'string', 'option', 'result', 'test'].map(m => 'std.' + m)
export const snippets = {
  'pub struct': 'pub struct ${1:Counter} {\n\t${2:value}:${3:int}\n}$0',
  impl: 'impl ${1:Counter} {\n\t$0\n}',
  'declare pub fn': 'declare pub ${1:name}(${2:value:int}):${3:int} {\n\treturn ${0:value}\n}',
  'proof / incorrect': 'proof {\n\t${1:true}\n} incorrect {\n\t${2:panic("Contract failed")}\n}$0'
}

// Native modules have signatures but no navigable Keldro source.
export const nativeModules = new Map([
  ['std.compile', [
    '--- Reject known failures at compile time and panic if a runtime check fails. Use alone in incorrect.',
    'declare pub prevent()',
    '--- Check a constant boolean at compile time and report the literal message on failure.',
    'declare pub assert(condition:boolean, message:string)'
  ].join('\n')],
  ['std.io', 'declare pub println(value:T)'],
  ['std.fmt', 'declare pub format(template:string, ...values):string\ndeclare pub to_string(value:T):string']
])
