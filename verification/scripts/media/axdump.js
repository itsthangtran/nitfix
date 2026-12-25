// Prints the accessibility tree of a process: osascript -l JavaScript axdump.js <process name> [depth]
function run(argv) {
  const lines = [];
  const all = Application('System Events').processes.whose({ name: argv[0] });
  const limit = Number(argv[1] || 9);
  const read = (element, name) => { try { return element[name]() ?? ''; } catch (e) { return ''; } };
  const walk = (element, depth) => {
    if (lines.length > 400) return;
    const parts = ['role', 'subrole', 'description', 'title', 'help'].map(name => read(element, name));
    const [at, size] = [read(element, 'position'), read(element, 'size')];
    let id = ''; try { id = element.attributes.byName('AXIdentifier').value() ?? ''; } catch (e) {}
    let actions = ''; try { actions = element.actions().map(action => action.name()).join(','); } catch (e) {}
    lines.push(' '.repeat(depth * 2) + parts.join('|') + `|${id}|${at}|${size}|${actions}`);
    if (depth < limit) { let children = []; try { children = element.uiElements(); } catch (e) {} children.forEach(child => walk(child, depth + 1)); }
  };
  for (const process of all()) { lines.push(`# ${process.name()} ${process.unixId()}`); process.uiElements().forEach(child => walk(child, 0)); }
  return lines.join('\n');
}
