"""What the HD version of the framework (SkeletonGame) asks of SDL2, drawn by the plugin (src/surface.rs)."""
import os
import sys
import types

import py2rt
import vpxhost
from vpxhost import Font, Surface

BLEND = {'ADD': 2, 'MOD': 4, 'BLEND': 1, 'NONE': 0}
KEYS = {'blacksrc': (0, 0, 0), 'greensrc': (0, 255, 0), 'magentasrc': (255, 0, 255)}


def rgba(c, default=(0, 0, 0, 0)):
    if c is None:
        return default
    if isinstance(c, int):
        return (c >> 16 & 255, c >> 8 & 255, c & 255, 255)
    c = tuple(max(0, min(255, int(v))) for v in c)
    return c if len(c) == 4 else c[:3] + (255,)


def picture(path, op=None):
    from PIL import Image
    try:
        image = Image.open(py2rt.resolve(path))
    except OSError:
        import runner
        runner.lacks(path)
        return Surface(32, 32)
    alpha = image.mode in ('RGBA', 'LA', 'PA') or 'transparency' in image.info
    image = image.convert('RGBA')
    return Surface.from_bits(image.width, image.height, image.tobytes(), 4, alpha, KEYS.get(op))


own_fonts = None  # The folder of the plugin, with a font for the computers that have none


def system_font(name):
    """A font of the computer, or the one of the plugin."""
    wanted = ''.join(c for c in (name or '').lower() if c.isalnum())
    home = os.path.expanduser('~')
    places = ['/System/Library/Fonts', '/Library/Fonts', home + '/Library/Fonts', os.path.join(os.environ.get('WINDIR', 'C:\\Windows'), 'Fonts'), '/usr/share/fonts', '/usr/local/share/fonts', home + '/.fonts', home + '/.local/share/fonts', own_fonts or '']
    found = {}
    for d in places:
        for folder, _, files in os.walk(d) if os.path.isdir(d) else ():
            for f in files:
                base, ext = os.path.splitext(f)
                if ext.lower() in ('.ttf', '.otf', '.ttc'):
                    found.setdefault(''.join(c for c in base.lower() if c.isalnum()), os.path.join(folder, f))
    for test in (lambda k: k == wanted, lambda k: k == wanted + 'regular', lambda k: wanted and k.startswith(wanted), lambda k: k == 'dejavusansbold', lambda k: 'arial' in k, lambda k: True):
        for k in sorted(found):
            if test(k):
                return found[k]
    return None


class Renderer:
    """Draws on its target: a picture, or the screen."""
    def __init__(self, manager): self.manager, self.target, self.color, self.scale = manager, None, (0, 0, 0, 0), (1, 1)
    renderer = property(lambda self: self)

    def on(self): return self.target if self.target is not None else self.manager.screen
    def clear(self, color=None): self.on().fill(rgba(color, (0, 0, 0, 255)))
    def present(self): self.manager.flip()

    def fill(self, rects, color=None):
        for r in [rects] if rects and not hasattr(rects[0], '__len__') else rects:
            self.on().fill(rgba(color, (0, 0, 0, 255)), tuple(r))

    def draw_rect(self, rects, color=None):
        for x, y, w, h in [rects] if rects and not hasattr(rects[0], '__len__') else rects:
            for r in ((x, y, w, 1), (x, y + h - 1, w, 1), (x, y, 1, h), (x + w - 1, y, 1, h)):
                self.on().fill(rgba(color, (0, 0, 0, 255)), r)

    def copy(self, src, srcrect=None, dstrect=None): self.on().blit(src.texture, srcrect, dstrect)


class Fonts:
    """The fonts, by the name the game gives them."""
    def __init__(self): self.fonts, self.default_font, self.size = {}, None, 30

    def add(self, font_path, alias=None, size=None):
        if not font_path:
            raise ValueError('no font')
        path = py2rt.resolve(font_path)
        if not os.path.isfile(path):
            import runner
            runner.lacks(font_path)
            path = system_font(alias)
        with open(path, 'rb') as f:
            self.fonts[alias] = Font(f.read())
        self.default_font = self.default_font or alias
        return self.fonts[alias]

    def get(self, alias):
        alias = alias or self.default_font
        if alias not in self.fonts:
            self.add(system_font(alias), alias)
        return self.fonts[alias]


def text_of(s):
    """A Python 2 string is bytes, that were UTF-8 for SDL2."""
    s = s if isinstance(s, str) else str(s)
    try:
        return s.encode('latin-1').decode('utf-8')
    except UnicodeError:
        return s


class DisplayManager:
    one = None

    def __init__(self, dots_w, dots_h, scale=1, *a, **k):
        self.dots_w, self.dots_h, self.scale = int(dots_w), int(dots_h), 1
        self.window_w, self.window_h = self.dots_w, self.dots_h
        self.screen = Surface(self.dots_w, self.dots_h, (0, 0, 0, 255))
        self.texture_renderer = Renderer(self)
        self.window = types.SimpleNamespace(show=lambda: None, hide=lambda: None, size=(self.dots_w, self.dots_h))
        self.font_manager = None
        self.factory = types.SimpleNamespace(from_image=picture)
        self.fill, self.clear = self.texture_renderer.fill, self.texture_renderer.clear

    @staticmethod
    def Init(*a, **k): DisplayManager.one = DisplayManager(*a, **k)
    @staticmethod
    def inst(): return DisplayManager.one
    def close(self): pass
    def show_window(self, show=True): pass

    # ---- Text

    def fonts_init(self, path, alias, size=30, color=None, bgcolor=None):
        self.font_manager = Fonts()
        self.font_manager.add(path or system_font(alias), alias)

    def font_add(self, font_path, font_alias, size=None, color=None, bgcolor=None, bold=False): return self.font_manager.add(font_path or system_font(font_alias), font_alias)
    def font_get_size(self, text, alias, size): return self.font_manager.get(alias).size(text_of(text), size)
    def font_render_text(self, msg, font_alias=None, size=None, width=None, color=None, bg_color=None): return self.font_manager.get(font_alias).render(text_of(msg), size or 30, rgba(color, (255, 255, 255, 255)), None if bg_color is None else rgba(bg_color))

    def font_render_bordered_text_dual(self, msg, font_alias=None, size=None, width=None, color=None, bg_color=None, border_width=1, border_color=None):
        f, t = self.font_manager.get(font_alias), text_of(msg)
        return f.render(t, size or 30, rgba(border_color), None, int(border_width)), f.render(t, size or 30, rgba(color, (255, 255, 255, 255)))

    def font_render_bordered_text(self, *a, **k):
        border = int(k.get('border_width', 1))
        out, inside = self.font_render_bordered_text_dual(*a, **k)
        out.blit(inside, None, (border, border, *inside.size))
        return out

    def font_render_bordered_text_Faster(self, target, at, msg, font_alias=None, size=None, width=None, color=None, bg_color=None, border_width=1, border_color=None):
        out, inside = self.font_render_bordered_text_dual(msg, font_alias, size, width, color, bg_color, border_width, border_color)
        target.blit(out, None, (at['x'], at['y'], *out.size))
        target.blit(inside, None, (at['x'] + border_width, at['y'] + border_width, *inside.size))
        return out.size[0]

    # ---- Pictures

    def new_texture(self, w, h, color=(0, 0, 0, 0)): return Surface(w, h, rgba(color))
    def texture_clear(self, t, color=None): t.fill(rgba(color, (0, 0, 0, 255)))
    def texture_from_surface(self, s): return s
    def load_surface(self, name): return picture(name)
    def load_texture(self, name, composite_op=None): return picture(name, composite_op)

    def make_texture_from_imagebits(self, width, height, bits, mode='RGB', composite_op=None):
        return Surface.from_bits(int(width), int(height), py2rt.to_bytes(bits), len(mode), mode == 'RGBA', KEYS.get(composite_op))

    def make_texture_from_bits(self, bits, width, height): return self.make_texture_from_imagebits(width, height, bits)
    def make_bits_from_texture(self, t, width, height, mode='RGBA'): return self.screen.bits(len(mode))

    def blit(self, source_tx, dest_tx, dest, area=None, special_flags=0, blendmode=None, alpha=None):
        if blendmode is not None:
            source_tx.set_mode(BLEND.get(blendmode, 0))
        if alpha is not None:
            source_tx.set_alpha(alpha)
        dest_tx.blit(source_tx, area, dest if len(dest) == 4 else (*dest, *(area[2:] if area else source_tx.size)))

    def roto_blit(self, source_tx, dest_tx, dest, area=None, angle=0, origin=None, flip=0): dest_tx.blit(source_tx, area, dest, angle, origin, int(flip))
    def copy_rect(self, src, dst=None, srcrect=None, dstrect=None): (dst or self.texture_renderer.on()).blit(src, srcrect, dstrect)
    def screen_blit(self, source_tx, area=None, x=0, y=0, expand_to_fill=False, flip=0): self.screen.blit(source_tx, area, None if expand_to_fill is True else (x, y, *source_tx.size), 0.0, None, int(flip))

    def mask(self, a, b):
        t = Surface(*a.size)
        box = (0, 0, *a.size)
        t.blit(a, None, box)
        b.set_mode(4)
        t.blit(b, None, box)
        b.set_mode(1)
        return t

    def combine(self, a, b, c):
        t = self.mask(b, c)
        t.blit(a, None, (0, 0, *a.size))
        return t

    def switch_target(self, t):
        before, self.texture_renderer.target = self.texture_renderer.target, t
        return before

    def draw_rect(self, color, rect, filled=False): (self.texture_renderer.fill if filled else self.texture_renderer.draw_rect)(list(rect), color)

    def flip(self):
        vpxhost.frame(self.dots_w, self.dots_h, self.screen.bits(3), 2)


def sdl2():
    """The few functions of SDL2 that the framework calls itself."""
    import runner

    def rectangle(r): return None if r is None else (r.x, r.y, r.w, r.h)

    def set_target(renderer, t): renderer.target = t
    main = runner.Stub('sdl2')
    main.__dict__.update(SDL_BLENDMODE_NONE=0, SDL_BLENDMODE_BLEND=1, SDL_BLENDMODE_ADD=2, SDL_BLENDMODE_MOD=4, SDL_FLIP_NONE=0, SDL_FLIP_HORIZONTAL=1, SDL_FLIP_VERTICAL=2, SDL_KEYDOWN=768, SDL_KEYUP=769, SDL_QUIT=256, SDL_WINDOW_FULLSCREEN=1, SDL_WINDOW_BORDERLESS=16,
                         SDL_SetTextureBlendMode=lambda t, m: t.set_mode(m), SDL_SetTextureAlphaMod=lambda t, a: t.set_alpha(a), SDL_SetTextureColorMod=lambda t, r, g, b: t.set_color(r, g, b), SDL_GetRenderTarget=lambda r: r.target, SDL_SetRenderTarget=set_target,
                         SDL_RenderCopy=lambda r, t, a, b: r.on().blit(t, rectangle(a), rectangle(b)), SDL_Rect=lambda x=0, y=0, w=0, h=0: types.SimpleNamespace(x=x, y=y, w=w, h=h), SDL_Delay=lambda ms: None, __path__=[])
    render = runner.Stub('sdl2.render')
    render.__dict__.update(SDL_TEXTUREACCESS_TARGET=2, SDL_CreateTexture=lambda r, f, a, w, h: Surface(w, h), SDL_RenderCopy=main.SDL_RenderCopy)
    ext = runner.Stub('sdl2.ext')
    ext.__dict__.update(get_events=lambda: [], SDLError=Exception, init=lambda: None, quit=lambda: None, TextureSprite=Surface, SoftwareSprite=Surface, __path__=[])
    rect = runner.Stub('sdl2.rect')
    rect.__dict__['SDL_Rect'] = main.SDL_Rect
    modules = {'sdl2': main, 'sdl2.ext': ext, 'sdl2.render': render, 'sdl2.rect': rect, 'sdl2.pixels': runner.Stub('sdl2.pixels'), 'sdl2.endian': runner.Stub('sdl2.endian'), 'sdl2.hints': runner.Stub('sdl2.hints'), 'sdl2.surface': runner.Stub('sdl2.surface'), 'sdl2.sdlttf': runner.Stub('sdl2.sdlttf'), 'sdl2.sdlimage': runner.Stub('sdl2.sdlimage')}
    for n, m in modules.items():
        if '.' in n:
            main.__dict__[n.partition('.')[2]] = m
    return modules


def install(fonts=None):
    global own_fonts
    own_fonts = fonts
    sys.modules.update(sdl2())
    # Many authors could not publish their fonts: the framework must ask for them all the same (see Fonts.add)
    path = py2rt.shim('os').path
    isfile = path.isfile
    path.__dict__['isfile'] = lambda p: isfile(p) or str(p).lower().endswith(('.ttf', '.otf', '.ttc'))
    font = sys.modules['pygame.font']
    font.__dict__.update(match_font=lambda name=None, *a, **k: system_font(name), init=lambda: None, get_init=lambda: True)
    py2rt.Finder.replaced['procgame.dmd.sdl2_displaymanager'] = lambda: {'sdl2_DisplayManager': DisplayManager, 'SDL2_DM': None, 'loadAnimationFromPNGSeq': None}
