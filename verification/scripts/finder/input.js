// Posts real input through the window server: osascript -l JavaScript input.js <command> ...
//   key <code> [mods]              mods: letters of c(ommand) s(hift) o(ption) t (control)
//   click <x> <y> [button] [mods] [count]
//   move <x> <y>                   glides there
//   drag <x> <y> <x2> <y2> <code>  presses a key halfway through the drag
//   drop <x> <y> <x2> <y2>         a slow drag that rests over its target, for the sidebar
//   hold <step> ...                step: +code, -code (modifier or key), mods stay as held; a number waits ms
ObjC.import('CoreGraphics');
ObjC.import('Foundation');
const FLAGS = { c: 1 << 20, s: 1 << 17, o: 1 << 19, t: 1 << 18 };
const MODIFIERS = { 55: 'c', 56: 's', 58: 'o', 59: 't' };
const flags = (mods) => [...(mods || '')].reduce((all, letter) => all | (FLAGS[letter] || 0), 0);
const sleep = (ms) => $.NSThread.sleepForTimeInterval(ms / 1000);
const post = (event) => $.CGEventPost($.kCGSessionEventTap, event);
function key(code, mask, down) {
  const event = $.CGEventCreateKeyboardEvent($(), code, down);
  if (MODIFIERS[code]) $.CGEventSetType(event, 12);
  const arrow = code >= 123 && code <= 126 ? (1 << 21) | (1 << 23) : 0;
  $.CGEventSetFlags(event, mask | arrow);
  post(event);
}
function mouse(type, x, y, button, mask, count) {
  const event = $.CGEventCreateMouseEvent($(), type, $.CGPointMake(x, y), button);
  $.CGEventSetFlags(event, mask || 0);
  if (count) $.CGEventSetIntegerValueField(event, 1, count);
  post(event);
}
function run(args) {
  const command = args.shift();
  if (command === 'key') {
    key(+args[0], flags(args[1]), true);
    sleep(30);
    key(+args[0], flags(args[1]), false);
  } else if (command === 'move') {
    const [x, y] = args.map(Number);
    for (let i = 12; i >= 0; i--) { mouse(5, x + (i ? i * 4 : 0), y - i * 6, 0); sleep(25); }
  } else if (command === 'click') {
    const [x, y, button] = [+args[0], +args[1], +(args[2] || 0)];
    const [down, up] = [[1, 2], [3, 4], [25, 26]][button];
    mouse(5, x, y, 0);
    sleep(120);
    for (let i = 1; i <= +(args[4] || 1); i++) {
      mouse(down, x, y, button, flags(args[3]), i);
      sleep(50);
      mouse(up, x, y, button, flags(args[3]), i);
      sleep(50);
    }
  } else if (command === 'drag') {
    const [x, y, x2, y2, code] = args.map(Number);
    mouse(5, x, y, 0); sleep(100);
    mouse(1, x, y, 0, 0, 1); sleep(150);
    for (let i = 1; i <= 10; i++) { mouse(6, x + ((x2 - x) * i) / 10, y + ((y2 - y) * i) / 10, 0); sleep(40); }
    if (code) { key(code, 0, true); sleep(30); key(code, 0, false); sleep(500); }
    mouse(2, x2, y2, 0, 0, 1);
  } else if (command === 'drop') {
    const [x, y, x2, y2] = args.map(Number);
    mouse(5, x, y, 0); sleep(200);
    mouse(1, x, y, 0, 0, 1); sleep(400);
    for (let i = 1; i <= 40; i++) { mouse(6, x + ((x2 - x) * i) / 40, y + ((y2 - y) * i) / 40, 0); sleep(30); }
    for (let i = 0; i < 8; i++) { mouse(6, x2 + (i % 2), y2, 0); sleep(100); }
    mouse(2, x2, y2, 0, 0, 1);
  } else if (command === 'hold') {
    let mask = 0;
    for (const step of args) {
      if (!/^[+-]/.test(step)) { sleep(+step); continue; }
      const code = Math.abs(+step), down = step[0] === '+';
      if (MODIFIERS[code]) mask = down ? mask | FLAGS[MODIFIERS[code]] : mask & ~FLAGS[MODIFIERS[code]];
      key(code, mask, down);
      sleep(80);
    }
  }
}
