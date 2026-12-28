"""Runs a pyprocgame game: its own program, unchanged, on a P-ROC board, a display and a sound card that are VPX.

The game is started as its author started it (`python game.py`). What it talks to is replaced: the board
(`procgame.fakepinproc`), the window that shows the display (`procgame.desktop`) and `pygame`.
"""
import inspect
import logging
import os
import re
import sys
import time
import traceback
import types

import pinproc
import py2rt
import vpxfiles
import vpxhost

DEBUG, INFO, WARNING, ERROR = range(4)


class Stop(BaseException):
    """The table is closed: goes through the `except Exception` of the games."""


def log(text, level=INFO):
    vpxhost.write_log(level, text)


class Console:
    """stdout and stderr: to the log of the game. The beginning goes in the log of VPX too: some games print at each turn."""
    encoding = 'utf-8'

    def __init__(self, level): self.level, self.line, self.left = level, '', 500
    full = property(lambda self: self.left <= 0)

    def write(self, s):
        *lines, self.line = (self.line + s).split('\n')
        self.line = self.line[-10000:]
        for l in lines:
            vpxhost.note(l.rstrip())
            if l.strip() and not self.full:
                log(l.rstrip(), self.level)
                self.left -= 1
                if self.full:
                    log('(the game prints a lot: the rest is in its own log)', self.level)
        return len(s)

    def flush(self): pass
    def isatty(self): return False


# ---- pygame -----------------------------------------------------------------------------------------------


class Nothing:
    """What the games ask of pygame and that has no use here."""
    def __init__(self, *a, **k): pass
    def __call__(self, *a, **k): return self
    def __getattr__(self, n):
        if n.startswith('__'):
            raise AttributeError(n)
        return self
    def __iter__(self): return iter(())
    def __len__(self): return 0
    def __getitem__(self, i): raise IndexError(i)
    def __bool__(self): return False
    def __int__(self): return 0
    def __float__(self): return 0.0
    def __index__(self): return 0
    def __add__(self, o): return o
    __radd__ = __sub__ = __add__
    def __lt__(self, o): return False
    __gt__ = __le__ = __ge__ = __lt__


NOTHING = Nothing()


class Stub(types.ModuleType):
    def __getattr__(self, n):
        if n.startswith('__'):
            raise AttributeError(n)
        return NOTHING


def path_of(f):
    return py2rt.resolve(getattr(f, 'name', f))


class Sound:
    lengths = {}

    def __init__(self, file=None, buffer=None, array=None): self.path, self.volume = path_of(file), 1.0

    def play(self, loops=0, maxtime=0, fade_ms=0, max_time=None):
        n = vpxhost.sound_play(self.path, self.volume, int(loops), int(max_time or maxtime or 0), int(fade_ms or 0))
        return None if n is None else Channel(n)

    def stop(self): vpxhost.sound_stop(self.path, 0)
    def fadeout(self, ms): vpxhost.sound_stop(self.path, max(1, int(ms)))
    def get_volume(self): return self.volume
    def get_num_channels(self): return vpxhost.sound_playing(self.path)

    def set_volume(self, v):
        self.volume = min(1.0, max(0.0, float(v)))
        vpxhost.sound_volume(self.path, self.volume)

    def get_length(self):
        if self.path not in Sound.lengths:
            Sound.lengths[self.path] = vpxhost.sound_length(self.path) or 0.0
        return Sound.lengths[self.path]


class Channel:
    def __init__(self, n): self.n = n
    def play(self, sound, loops=0, maxtime=0, fade_ms=0): vpxhost.sound_play(sound.path, sound.volume, int(loops), int(maxtime), int(fade_ms), self.n)
    def stop(self): vpxhost.channel('stop', self.n)
    def fadeout(self, ms): vpxhost.channel('stop', self.n, max(1, ms))
    def set_volume(self, v, right=None): vpxhost.channel('volume', self.n, v)
    def get_busy(self): return vpxhost.channel('busy', self.n)
    def __getattr__(self, n): return NOTHING


class Music:
    file, volume = None, 1.0

    def load(self, f):
        self.file = path_of(f)
        vpxhost.music_load(self.file)

    def play(self, loops=0, start=0.0, fade_ms=0):
        if self.file:
            vpxhost.music_play(self.file, int(loops), float(start), int(fade_ms))

    def rewind(self): self.play()
    def stop(self): vpxhost.music_stop(0)
    def fadeout(self, ms): vpxhost.music_stop(max(1, int(ms)))
    def pause(self): vpxhost.music_pause(True)
    def unpause(self): vpxhost.music_pause(False)
    def get_volume(self): return self.volume
    def get_busy(self): return vpxhost.music_position() is not None

    def set_volume(self, v):
        self.volume = min(1.0, max(0.0, float(v)))
        vpxhost.music_volume(self.volume)

    def get_pos(self):
        p = vpxhost.music_position()
        return -1 if p is None else int(p * 1000)

    def __getattr__(self, n): return NOTHING


def pygame():
    mixer = Stub('pygame.mixer')
    count = [8]

    def set_num_channels(n):
        count[0] = int(n)
        vpxhost.channel('count', -1, n)

    def find_channel(force=False):
        n = next((i for i in range(count[0]) if not vpxhost.channel('busy', i)), 0 if force else None)
        return None if n is None else Channel(n)
    mixer.__dict__.update(Sound=Sound, Channel=Channel, music=Music(), stop=lambda: vpxhost.channel('stop'), fadeout=lambda ms: vpxhost.channel('stop', -1, max(1, ms)), get_busy=lambda: vpxhost.channel('busy'),
                          pause=lambda: vpxhost.channel('pause', -1, 1), unpause=lambda: vpxhost.channel('pause'), set_num_channels=set_num_channels, get_num_channels=lambda: count[0], find_channel=find_channel, get_init=lambda: (44100, -16, 2))
    keys = {'K_%s' % c: ord(c) for c in 'abcdefghijklmnopqrstuvwxyz0123456789'}
    keys.update({n: 300 + i for i, n in enumerate('QUIT KEYDOWN KEYUP MOUSEBUTTONDOWN MOUSEBUTTONUP MOUSEMOTION USEREVENT FULLSCREEN NOFRAME DOUBLEBUF HWSURFACE RESIZABLE SRCALPHA K_LCTRL K_RCTRL K_LSHIFT K_RSHIFT K_LALT K_RALT K_ESCAPE K_RETURN K_SPACE K_UP K_DOWN K_LEFT K_RIGHT K_TAB K_BACKSPACE K_COMMA K_PERIOD K_SLASH K_MINUS K_EQUALS K_SEMICOLON K_QUOTE K_LEFTBRACKET K_RIGHTBRACKET K_BACKSLASH K_BACKQUOTE K_DELETE K_HOME K_END K_PAGEUP K_PAGEDOWN K_INSERT'.split())})
    keys.update({'K_F%d' % i: 400 + i for i in range(1, 16)})
    locals_ = Stub('pygame.locals')
    locals_.__dict__.update(keys, __all__=list(keys))
    clock = types.SimpleNamespace(tick=lambda *a: 16, get_fps=lambda: 60.0, get_time=lambda: 16)
    main = Stub('pygame')
    main.__dict__.update(keys, mixer=mixer, locals=locals_, error=Exception, init=lambda: (1, 0), quit=lambda: None, get_init=lambda: True, time=types.SimpleNamespace(get_ticks=lambda: int(vpxhost.time() * 1000), wait=time.sleep, delay=lambda ms: None, Clock=lambda: clock), __path__=[])
    modules = {'pygame': main, 'pygame.mixer': mixer, 'pygame.locals': locals_}
    for n in 'display event key image transform font draw surfarray movie sprite joystick mouse'.split():
        modules['pygame.' + n] = main.__dict__[n] = Stub('pygame.' + n)
    modules['pygame.event'].__dict__.update(get=lambda *a: [], poll=lambda: NOTHING)
    # The windows of the games asked it for their pixels; calling the system is not for a game
    modules['ctypes'] = Stub('ctypes')
    modules['ctypes'].__dict__.update(__path__=[])
    modules['ctypes.util'] = Stub('ctypes.util')
    main.__dict__['Surface'] = Nothing
    return modules


# ---- The display ------------------------------------------------------------------------------------------


class Screen:
    """Where the frames come from: the window of the game if it has one, else the board."""
    window = False


def show(frame, kind=0):
    vpxhost.frame(*frame.dot_size(), frame.dots(), kind)


class Desktop:
    """The window of the game."""
    exit_event_type = 99
    kind = 0
    HD = False
    mm_banners, mm_gimmick = ['banner'] * 6 + ['GIMMICK'], ['a', 'b']  # Cactus Canyon Continued looks at them

    def __init__(self, *a, **k): self.key_map = {}

    def draw(self, frame):
        if hasattr(frame, 'dot_size'):  # Else two lines of text, that the segments show already
            Screen.window = True
            show(frame, self.kind)

    def add_key_map(self, key, switch_number): self.key_map[key] = switch_number
    def clear_key_map(self): self.key_map = {}
    def get_keyboard_events(self): return []
    def blit(self, *a): self.HD = True
    def clear_hd(self): self.HD = False
    def __getattr__(self, n): return NOTHING


class ColorDesktop(Desktop):
    kind = 1


# ---- The board --------------------------------------------------------------------------------------------

state = types.SimpleNamespace(game=None, sys11=None, reached=False, setup=False, wiring={})


def find_wiring(folder, plugin):
    """How this game is wired, when it is not like the manual of the machine (see wiring/README.md)."""
    import yaml
    own = os.path.join(folder, 'vpx.yaml')
    known = os.path.join(plugin, 'wiring')
    for p in [own] + ([os.path.join(known, f) for f in sorted(os.listdir(known)) if f.endswith('.yaml')] if os.path.isdir(known) else []):
        if os.path.isfile(p):
            with open(p, encoding='utf-8') as f:
                w = yaml.safe_load(f) or {}
            if p == own or os.path.isfile(os.path.join(folder, str(w.get('file')))):
                log('Wiring: %s' % os.path.basename(p))
                return w
    return {}


def number(machine, name):
    return pinproc.decode(machine, name)


class Numbers:
    """The numbers of VPinMAME, that the tables use, and the ones of the board."""

    def __init__(self, machine, sys11, wiring={}):
        sys11 = {'plain': True, 'matrix': False}.get(wiring.get('numbering'), sys11)
        self.number(machine, sys11)
        for kind in ('coils', 'switches', 'lamps'):
            getattr(self, kind).update({int(n): number(machine, str(name)) for n, name in (wiring.get(kind) or {}).items()})
        if wiring.get('relay'):
            self.relay = number(machine, str(wiring['relay']))

    def number(self, machine, sys11):
        wpc = machine in (pinproc.MachineTypeWPCAlphanumeric, pinproc.MachineTypeWPC, pinproc.MachineTypeWPC95)
        self.relay, self.game_on = None, 31
        if sys11 is None:
            sys11 = machine == pinproc.MachineTypeWPCAlphanumeric
        if wpc:
            self.coils = {n: number(machine, 'C%02d' % n) for n in (*range(1, 29), *range(37, 45), *range(49, 64))}
            self.coils.update({n: number(machine, c) for n, c in ((33, 'FURM'), (34, 'FURH'), (35, 'FULM'), (36, 'FULH'), (45, 'FLRM'), (46, 'FLRH'), (47, 'FLLM'), (48, 'FLLH'))})
            self.gi = {n: number(machine, 'G%02d' % (n + 1)) for n in range(5)}
            if sys11:
                self.lamps = {n: 79 + n for n in range(1, 65)}
                self.switches = {n: number(machine, 'S%d%d' % ((n - 1) // 8 + 1, (n - 1) % 8 + 1)) for n in range(1, 65)}
                self.switches.update({82: number(machine, 'SF1'), 84: number(machine, 'SF2')})
                # Coils 1 to 8 and 25 to 32 share their wires: a relay chooses
                self.relay, self.game_on = number(machine, 'C12'), 23
                self.coils.update({n: 39 + n for n in range(25, 33)})
            else:
                self.lamps = {c * 10 + r: number(machine, 'L%d%d' % (c, r)) for c in range(1, 9) for r in range(1, 9)}
                self.switches = {c * 10 + r: number(machine, 'S%d%d' % (c, r)) for c in range(1, 10) for r in range(1, 9)}
                self.switches.update({n: number(machine, 'SD%d' % n) for n in range(1, 9)})
                self.switches.update({110 + n: number(machine, 'SF%d' % n) for n in range(1, 9)})
        else:
            self.gi = {}
            self.game_on = {pinproc.MachineTypeSternWhitestar: 15, pinproc.MachineTypeSternSAM: 48}.get(machine, 31)
            stern = machine in (pinproc.MachineTypeSternWhitestar, pinproc.MachineTypeSternSAM)
            self.coils = {n: number(machine, 'C%02d' % n) if stern else n for n in range(0 if not stern else 1, 33 if stern else 64)}
            self.lamps = {n: number(machine, 'L%02d' % n) if stern else 64 + n for n in range(1, 81 if stern else 128)}
            self.switches = {n: number(machine, 'S%02d' % n) if stern else n for n in range(1, 65 if stern else 128)}


def board(module):
    """The simulated board of the framework, plugged into VPX."""
    base = module.FakePinPROC

    class Board(base):
        numbers = None
        numbering = 0
        flippers = {}  # Switch of a flipper -> its coils answer
        lines = None  # The framework answers to any name it does not know

        def __init__(self, machine_type):
            self.switch_events = []
            self.switch_rules = [{'notifyHost': False, 'drivers': []} for _ in range(1024)]
            base.__init__(self, machine_type)
            # The HD framework chooses its way to get the events when it starts
            self.next_events = self.__dict__.pop('get_events', None) or types.MethodType(base.get_events, self)
            self.flippers = {}
            self.machine = pinproc.normalize_machine_type(machine_type)

        def dmd_draw(self, frame):
            if not Screen.window:
                show(frame)

        def aux_send_commands(self, address, commands):
            """The program of the auxiliary bus: a character, then its segments, for both lines."""
            lines, at = [[0] * 16, [0] * 16], None
            for c in commands:
                if c['command'] or not c['active']:
                    continue
                strobe, data = c['enables'], c['data']
                if strobe == 8:
                    at = data
                elif 9 <= strobe <= 12 and at is not None and at < 16:
                    lines[(strobe - 9) // 2][at] |= data << (8 * ((strobe - 9) % 2))
            if at is not None:
                vpxhost.segments(lines)

        def switch_update_rule(self, num, state, rule_params, drivers, *a, **k):
            r = base.switch_update_rule(self, num, state, rule_params, drivers, *a, **k)
            if num in self.flippers:
                self.flippers[num] = self.flippers[num] if state != 'closed_nondebounced' else bool(drivers)
            return r

        def plug(self):
            """Before the first turn of the game: the wires, and the switches as they are on the table."""
            self.numbering = vpxhost.numbering()
            n = self.numbers = Numbers(self.machine, True if state.sys11 or self.numbering == 2 else False if self.numbering == 1 else None, state.wiring)
            self.by_number = {}
            for s in state.game.switches:
                for vp, pr in n.switches.items():
                    if pr == s.number:
                        self.by_number[vp] = s
            drivers = self.drivers
            none = types.SimpleNamespace(curr_state=0)

            def line(size, table):
                def driver(i):
                    try:
                        return drivers[table[i]] if i in table else none
                    except (KeyError, IndexError):
                        return none
                return [driver(i) for i in range(size)]
            self.lines = line(64, n.coils), line(128, n.lamps), line(8, n.gi)
            for f in (state.game.config or {}).get('PRFlippers') or ():
                try:
                    n = state.game.switches[f].number
                    self.flippers[n] = bool(self.switch_rules[2 * 256 + n]['drivers'])
                except (KeyError, IndexError):
                    pass
            values = vpxhost.all_switches()
            for vp in self.by_number:
                self.set_switch(vp, values[vp])

        def set_switch(self, vp, on):
            s = self.by_number.get(vp)
            if s is None:
                return
            closed = on != (s.type == 'NC')
            for kind in ((pinproc.EventTypeSwitchClosedNondebounced, pinproc.EventTypeSwitchClosedDebounced) if closed else (pinproc.EventTypeSwitchOpenNondebounced, pinproc.EventTypeSwitchOpenDebounced)):
                self.add_switch_event(s.number, kind)

        def outputs(self):
            coils, lamps, gi = ([1 if d.curr_state else 0 for d in l] for l in self.lines)
            # The coil that tells the table that the flippers work, for the ones that do not wait for the game to move them
            if any(self.flippers.values()):
                coils[self.numbers.game_on] = 1
            if self.numbers.relay is not None:
                on = self.drivers[self.numbers.relay].curr_state
                coils[1:9] = [0] * 8 if on else coils[1:9]
                coils[25:33] = coils[25:33] if on else [0] * 8
            vpxhost.outputs(bytes(coils), bytes(lamps), bytes(gi))

        def get_events(self):
            if vpxhost.stopping():
                raise Stop
            if self.lines is None or (self.numbering != vpxhost.numbering()):
                self.plug()
            self.outputs()
            for vp, on in vpxhost.switches(1.0):
                self.set_switch(vp, on)
            if vpxhost.stopping():
                raise Stop
            self.outputs()  # The flippers answer to their switch without the game
            return self.next_events()
    Board.__name__ = 'FakePinPROC'
    module.FakePinPROC = Board


def controller(module):
    """The main loop goes on after an error of the game, that is written in the log."""
    cls = module.GameController
    seen = {}

    def report():
        text = traceback.format_exc()
        key = text.split('\n')[-3:]
        seen[str(key)] = n = seen.get(str(key), 0) + 1
        if n == 1:
            log(text, ERROR)
        elif n in (10, 100, 1000):
            log('%s (%d times)' % (text.strip().split('\n')[-1], n), ERROR)

    def guard(name):
        f = getattr(cls, name, None)
        if f is None:
            return

        def g(self, *a, **k):
            try:
                return f(self, *a, **k)
            except Exception:
                report()
        setattr(cls, name, g)
    guard('process_event')
    process_config = cls.process_config

    def with_relay(self, *a, **k):
        process_config(self, *a, **k)
        if self.machine_type == pinproc.MachineTypeWPCAlphanumeric:
            # The framework switches on the relay of the flippers, that some games forgot to describe
            try:
                self.coils[79]
            except KeyError:
                self.coils.add('flipperRelay', sys.modules['procgame.game'].Driver(self, 'flipperRelay', 79))
    cls.process_config = with_relay
    run_loop = cls.run_loop

    def loop(self, *a, **k):
        state.game, state.reached = self, True
        log('The game is ready')
        many_missing()
        while True:
            try:
                return run_loop(self, *a, **k)
            except Exception:
                if vpxhost.stopping():
                    raise Stop from None
                report()
                if max(seen.values()) >= 5000:
                    raise RuntimeError('The game only gives errors') from None
    cls.run_loop = loop


# ---- The start --------------------------------------------------------------------------------------------


def configure(module, folder, framework):
    """config.yaml, written for the computer of the author."""
    values = module.values if isinstance(module.values, dict) else {}
    for key, more in (('font_path', ('shared/dmd', 'dmd', 'assets/dmd', 'assets/fonts', 'fonts')), ('config_path', ('shared/config', 'config', '')), ('hdfont_path', ('assets/fonts', 'shared/hdfonts'))):
        old = values.get(key) or []
        l = [old] if isinstance(old, str) else list(old)
        for base in (folder, framework):
            l += [os.path.join(base, m) + '/' for m in more if base]
        l = [p for p in dict.fromkeys(l) if os.path.isdir(py2rt.resolve(p))]
        values[key] = l if key != 'hdfont_path' or not isinstance(old, str) else (l[0] if l else old)
    values.update(pinproc_class='procgame.fakepinproc.FakePinPROC', use_desktop=True, usb_update=False, shutdown_flag=False, keyboard_switch_map={}, dmd_grid_path=None, dot_filter=False, dmd_dot_filter=False, rgb_dmd=None)
    # A server on the network to press the switches from another computer: here the table does it
    values['default_modes'] = dict(values.get('default_modes') or {}, osc_input=False)
    values.setdefault('base_path', folder + '/')
    values.setdefault('game_serial', 'VPX')
    module.values = values
    if not hasattr(module.load, 'again'):
        load = module.load

        def again():  # Some games read the file again
            load()
            configure(module, folder, framework)
        again.again = True
        module.load = again


def sources(folder):
    """The Python files at the top of the folder, with their text."""
    for f in sorted(os.listdir(folder)):
        p = os.path.join(folder, f)
        if f.endswith('.py') and os.path.isfile(p):
            with open(p, 'rb') as h:
                yield p, h.read().decode('latin-1')


missing = set()


def lacks(path):
    """A file the game asks for and that its author did not publish: it goes on without it."""
    if path not in missing:
        missing.add(path)
        log('Missing file: %s' % path, WARNING)


def many_missing(least=10):
    """Many games come in two downloads: whoever forgot the second one must understand it from the log."""
    if len(missing) >= least:
        log('%d files of this game are missing, %s for example. Its sounds and pictures are often a second download: see https://github.com/Le-Syl21/vpx-pyprocgame/blob/main/docs/GAMES.md' % (len(missing), os.path.basename(sorted(missing)[0])), WARNING)


def usual_font(name):
    """The font of the framework that is the closest in height to one that is not there."""
    m = re.search(r'(\d+)\s*[xX]', os.path.basename(name)) or re.search(r'(\d+)', os.path.basename(name))
    height = int(m[1]) if m else 7
    usual = {7: 'Font07x5.dmd', 9: 'Font09x7.dmd', 14: 'Font14x10.dmd', 18: 'Font18x12.dmd'}
    return usual[min(usual, key=lambda h: abs(h - height))]


def family(name):
    """beware20aa.dmd: ('beware', 20, 'aa.dmd')"""
    m = re.match(r'(\D+)(\d+)(.*)', os.path.basename(name.replace('\\', '/')).lower())
    return (m[1], int(m[2]), m[3]) if m else None


def relative(name, folders):
    """The font of the same family that is the closest in size, if the author published one: it has the same margins."""
    asked = family(name)
    if not asked or asked[0].strip('_-') == 'font':  # Font07x5, Font_6x6: not a family
        return None
    found = []
    for d in folders:
        for f in sorted(os.listdir(d)) if os.path.isdir(d) else ():
            has = family(f)
            if has and has[0] == asked[0] and f.lower().endswith('.dmd'):
                found.append((abs(has[1] - asked[1]), has[2] != asked[2], f, os.path.join(d, f)))
    return min(found)[3] if found else None


def raise_text(font, asked, found):
    """A font of the same family but bigger: its letters are lower in their cells, and would touch the bottom of the display."""
    up, cell = family(found)[1] - family(asked)[1], font.char_size
    if up > 0 and not any(font.bitmap.get_dot(x, line * cell + y) for line in range(10) for y in range(up) for x in range(10 * cell)):
        draw = font.draw
        font.draw = lambda frame, text, x, y, *a, **k: draw(frame, text, x, y - up, *a, **k)
    return font


def fonts(module):
    named, load = module.font_named, module.Font.load

    def folders(name=''):
        """Where the fonts of the game may be."""
        own = [py2rt.resolve(p) for p in getattr(module, 'font_path', ())] + [os.path.dirname(py2rt.resolve(name))]
        return [d for d in own + [os.path.join(a, 'dmd') for a in py2rt.aliases] if d]

    def lenient(self, filename, *a, **k):
        if not os.path.isfile(py2rt.resolve(filename)):
            lacks(filename)
            other = relative(filename, folders(filename))
            if other:
                r = load(self, other, *a, **k)
                raise_text(self, filename, other)
                return r
            filename = 'shared/dmd/' + usual_font(filename)
            filename = next((p for p in (os.path.join(d, filename) for d in py2rt.aliases) if os.path.isfile(p)), filename)
        return load(self, filename, *a, **k)
    module.Font.load = lenient

    def font_named(name, *a, **k):
        try:
            return named(name, *a, **k)
        except (ValueError, OSError):
            lacks(name)
            other = relative(name, folders())
            return raise_text(module.Font(other), name, other) if other else named(usual_font(name))
    module.font_named = font_named


def animations(module):
    """A picture that is not there is replaced by a black one."""
    cls = module.Animation
    load = cls.load

    def lenient(self, filename, *a, **k):
        try:
            return load(self, filename, *a, **k) or self
        except (OSError, ValueError) as e:
            if isinstance(e, ValueError) and 'could not locate' not in str(e):
                raise
            lacks(getattr(e, 'filename', None) or filename)
            self.width, self.height = 128, 32
            self.frames = [module.Frame(128, 32) if hasattr(module, 'Frame') else sys.modules['procgame.dmd.dmd'].Frame(128, 32)]
            return self
    cls.load = lenient


def gameitems(module):
    """A collection did not always need a name."""
    cls = module.AttrCollection
    init = cls.__init__
    if init is not object.__init__ and len(inspect.signature(init).parameters) == 2:
        cls.__init__ = lambda self, name='': init(self, name)


def lampshows(module):
    """A light show that is not there is an empty one."""
    for name in ('LampShow', 'LampShowMode'):
        cls = getattr(module, name, None)
        if cls is None or 'load' not in cls.__dict__:
            continue

        def lenient(self, filename, *a, load=cls.load, **k):
            try:
                return load(self, filename, *a, **k)
            except OSError:
                lacks(filename)
        cls.load = lenient


GAME_CLASS = re.compile(r'^class\s+(\w+)\s*\(([^)]*(?:BasicGame|SkeletonGame|GameController|BasicRecordableGame)[^)]*)\)', re.M)


def programs(folder):
    """The files that start a game, the likeliest first."""
    found = []
    for p, text in sources(folder):
        text = re.sub(r'#.*', '', text)
        if re.search(r'\brun_loop\s*\(|\brun_proc_game\s*\(', text) and (re.search(r'__name__\s*==', text) or re.search(r'^\w+\.run_loop\s*\(', text, re.M)):
            found.append((not GAME_CLASS.search(text), p))
    return [p for _, p in sorted(found)]


def machine_file(folder):
    """The YAML file that describes the machine."""
    for d in ('.', 'config', 'shared/config'):
        d = os.path.normpath(os.path.join(folder, d))
        for f in sorted(os.listdir(d)) if os.path.isdir(d) else ():
            p = os.path.join(d, f)
            if f.endswith(('.yaml', '.yml')) and os.path.isfile(p):
                with open(p, 'rb') as h:
                    if re.search(rb'^PRGame\s*:', h.read(), re.M):
                        return p
    return None


def make(cls, machine):
    """Creates a game whose class is known."""
    setup = cls.__dict__.get('setup') or getattr(cls, 'setup', None)
    if setup:
        def once(self, *a, **k):
            state.setup = True
            return setup(self, *a, **k)
        cls.setup = once
    if machine and not hasattr(cls, 'yamlpath'):
        cls.yamlpath = machine
    needed = [p for p in list(inspect.signature(cls.__init__).parameters.values())[1:] if p.default is p.empty and p.kind is p.POSITIONAL_OR_KEYWORD]
    kind = None
    if machine:
        with open(machine, 'rb') as h:
            m = re.search(rb'^\s+machineType\s*:\s*[\'"]?(\w+)', h.read(), re.M)
        kind = m and m[1].decode()
    game = cls(*([kind] if needed else []))
    if setup and not state.setup:
        game.setup()
    return game


def start(folder):
    """Runs the program of the game, or creates its class when it has none that works."""
    machine = machine_file(folder)
    for p in programs(folder):
        log('Starting %s' % os.path.basename(p))
        sys.argv = [p] + ([machine] if machine and 'sys.argv' in open(p, encoding='latin-1').read() else [])
        try:
            py2rt.run_file(p)
        except (Exception, SystemExit) as e:
            if vpxhost.stopping():
                return
            log('%s: %s' % (os.path.basename(p), ''.join(traceback.format_exception(e))), ERROR if state.reached else WARNING)
        if state.reached:
            return
        # Another try starts from nothing
        py2rt.forget()
        sys.path[:] = [folder] + [d for d in sys.path if d in py2rt.Finder.known]
        state.setup = False
    for p, text in sources(folder):
        m = GAME_CLASS.search(text)
        if m:
            name = os.path.splitext(os.path.basename(p))[0]
            log('Creating %s.%s' % (name, m[1]))
            game = make(getattr(__import__(name), m[1]), machine)
            return game.run_loop()
    raise RuntimeError('no pyprocgame game in ' + folder)


def run(folder, name, plugin, cache, sys11, python3=None):
    folder, plugin = str(folder), str(plugin)
    framework = os.path.join(plugin, 'framework')
    lib = os.path.join(plugin, 'lib')  # yaml, PIL
    if os.path.isdir(lib) and lib not in sys.path:
        sys.path.append(lib)
    sys.stdout, sys.stderr = Console(DEBUG), Console(INFO)
    logging.getLogger().handlers.clear()
    state.__dict__.update(game=None, sys11=True if sys11 else None, reached=False, setup=False, wiring=find_wiring(folder, plugin))
    Screen.window = False
    missing.clear()
    vpxfiles.install()
    py2rt.forget()
    # A game may come with its own version of the framework; else, the HD one is for the games made with SkeletonGame
    homes = [folder] + ([os.path.dirname(folder)] if os.path.isfile(os.path.join(folder, '__init__.py')) else [])
    if not any(os.path.isdir(os.path.join(h, 'procgame')) for h in homes):
        hd = any(re.search(r'^\s*(from|import)\b.*(\bSkeletonGame\b|\bAdvancedMode\b|\brun_proc_game\b|procgame\.assetmanager)', text, re.M) for _, text in sources(folder))
        homes.append(os.path.join(framework, 'hd' if hd else 'classic'))
    hd = any(os.path.isfile(os.path.join(h, 'procgame', 'dmd', 'sdl2_displaymanager.py')) for h in homes)
    py2rt.install(homes, vpxhost.syntax, str(cache) if cache else None, folder)
    py2rt.aliases.append(framework)  # Its `shared` folder, with the usual fonts
    sys.modules.update(pygame())
    clock = py2rt.shim('time').__dict__
    origin = time.time()
    clock.update(time=lambda: origin + vpxhost.time(), clock=vpxhost.time)
    py2rt.Finder.replaced.clear()
    py2rt.Finder.pattern = None
    if hd:
        import hd as graphics
        graphics.install(os.path.join(plugin, 'fonts'))
    else:
        # The windows of the games: procgame.desktop, and those that some authors wrote
        py2rt.Finder.pattern = re.compile(r'(^|\.)\w*desktop\w*$'), lambda: {'Desktop': Desktop, 'EP_Desktop': ColorDesktop}
    py2rt.Finder.after.update({'procgame.fakepinproc': [board], 'procgame.game.game': [controller], 'procgame.config': [lambda m: configure(m, folder, framework)], 'procgame.dmd.font': [fonts], 'procgame.lamps': [lampshows], 'procgame.game.gameitems': [gameitems], 'procgame.dmd.animation': [animations]})
    if python3:
        try:
            if py2rt.export(folder, str(python3)):
                log('The Python 3 version of the game is in %s' % python3)
        except Exception as e:
            log('The Python 3 version of the game was not written: %s' % e, WARNING)
    vpxhost.file_converted()  # From here on, the plugin takes no more module in that folder
    if os.environ.get('PYPROCGAME_SEED'):  # Tests: two runs must be the same
        import random
        random.seed(int(os.environ['PYPROCGAME_SEED']))
    path = sys.path[:]
    sys.path.insert(0, folder)  # Where Python puts the folder of the program
    try:
        start(folder)
    except Stop:
        pass
    except Exception:
        many_missing(1)
        raise
    finally:
        sys.path[:] = path
        logging.getLogger().handlers.clear()
        state.game = None
        py2rt.forget()
        import gc
        gc.collect()
        vpxfiles.finish()
    log('The game is over')
