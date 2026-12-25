// Real input for the guest: osascript -l JavaScript drive.js <command> [numbers].
ObjC.import('Cocoa');
const OPTION = 0x80000, COMMAND = 0x100000, SHIFT = 0x20000;
const wait = seconds => delay(seconds);
function mouse(type, x, y, flags) {
  const event = $.CGEventCreateMouseEvent($(), type, { x: x, y: y }, 0);
  $.CGEventSetFlags(event, flags || 0);
  $.CGEventPost(0, event);
  wait(0.03);
}
function click(x, y, flags) {
  mouse(5, x, y, flags); mouse(1, x, y, flags); mouse(2, x, y, flags);
}
function drag(x1, y1, x2, y2) {
  mouse(5, x1, y1); mouse(5, x1 + 1, y1 + 1); mouse(1, x1, y1);
  for (let step = 1; step <= 10; step++) mouse(6, x1 + (x2 - x1) * step / 10, y1 + (y2 - y1) * step / 10);
  mouse(2, x2, y2);
}
function key(code, flags) {
  for (const down of [true, false]) {
    const event = $.CGEventCreateKeyboardEvent($(), code, down);
    $.CGEventSetFlags(event, flags || 0);
    $.CGEventPost(0, event);
    wait(0.02);
  }
}
function media(code) {
  for (const state of [0xa, 0xb]) {
    const event = $.NSEvent.otherEventWithTypeLocationModifierFlagsTimestampWindowNumberContextSubtypeData1Data2(
      14, { x: 0, y: 0 }, state << 8, 0, 0, $(), 8, (code << 16) | (state << 8), -1);
    $.CGEventPost(0, event.CGEvent);
    wait(0.03);
  }
}
function run(argv) {
  const [name, ...rest] = argv;
  const n = rest.map(Number);
  const commands = {
    click: () => click(n[0], n[1]),
    optclick: () => click(n[0], n[1], OPTION),
    move: () => mouse(5, n[0], n[1]),
    drag: () => drag(...n),
    key: () => key(n[0], rest.slice(1).reduce((all, mod) => all | { cmd: COMMAND, shift: SHIFT, opt: OPTION, ctrl: 0x40000 }[mod], 0)),
    media: () => media(n[0]),
    pointer: () => { const p = $.CGEventGetLocation($.CGEventCreate($())); return `${p.x} ${p.y}`; },
  };
  return commands[name]();
}
